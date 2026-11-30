//! Cross-account message transfer worker: drains the queued transfer table one
//! item at a time, fetching each message's raw RFC822 content from its source
//! account and inserting it into the target account under the target label
//! (preserving unread state and the source's CATEGORY_* label, defaulting to
//! CATEGORY_PERSONAL), marking each item done or failed. When a moved mail
//! carries its own user labels, those labels are resolved (and created as
//! needed) on the target account and applied alongside the target label. Paired
//! with `label_copy`, which plans which messages get queued here.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use gn_core::types::{LabelType, TransferKind, TransferRow};
use gn_store::{Store, now_ms};

use crate::label_copy::{label_color_pair, resolve_target_label_id};
use crate::{GmailApi, Notify, Result};

/// Drains the transfer queue. `on_done` fires per completed transfer;
/// `on_labels_changed(account)` fires once per target account that gained a
/// newly created label, after the queue drains, so the caller can resync labels.
pub fn process_transfers(
    store: &Store,
    client_for: &dyn Fn(i64) -> Arc<dyn GmailApi>,
    notify: Notify<'_>,
    now: i64,
    on_done: Option<&dyn Fn(&TransferRow)>,
    on_labels_changed: Option<&dyn Fn(i64)>,
) -> Result<()> {
    // Carried-label bookkeeping, scoped to this run: dedupe label creation across
    // a thread's messages, and remember which targets gained a new label so we can
    // refresh their local label list once the queue drains.
    let mut label_id_cache: HashMap<(i64, String), String> = HashMap::new();
    let mut accounts_with_new_labels: BTreeSet<i64> = BTreeSet::new();
    loop {
        let Some(item) = store.claim_next_transfer(now)? else {
            if let Some(cb) = on_labels_changed {
                for account_id in &accounts_with_new_labels {
                    cb(*account_id);
                }
            }
            return Ok(());
        };
        notify();
        let outcome = (|| -> Result<()> {
            if item.kind == TransferKind::Label {
                apply_label_to_existing_copy(store, client_for, &item)?;
            } else {
                copy_message(store, client_for, &item, &mut label_id_cache, &mut accounts_with_new_labels)?;
            }
            Ok(())
        })();
        match outcome {
            Ok(()) => {
                if let Some(cb) = on_done {
                    cb(&item);
                }
            }
            Err(e) => store.mark_transfer_failed(item.id, &e.to_string(), now)?,
        }
        notify();
    }
}

fn copy_message(
    store: &Store,
    client_for: &dyn Fn(i64) -> Arc<dyn GmailApi>,
    item: &TransferRow,
    cache: &mut HashMap<(i64, String), String>,
    created_in: &mut BTreeSet<i64>,
) -> Result<()> {
    let raw = client_for(item.source_account_id).get_message_raw(&item.message_id)?;
    let mut labels = vec![item.target_label_id.clone()];
    if item.unread {
        labels.push("UNREAD".to_owned());
    }
    let source_label_ids = store.get_message_label_ids(item.source_account_id, &item.message_id)?;
    let category_labels: Vec<String> =
        source_label_ids.iter().flatten().filter(|l| l.starts_with("CATEGORY_")).cloned().collect();
    if category_labels.is_empty() {
        labels.push("CATEGORY_PERSONAL".to_owned());
    } else {
        labels.extend(category_labels);
    }
    let target = client_for(item.target_account_id);
    // A plain move (target_label_id == "INBOX") carries the mail's own user
    // labels onto the target, creating them there when missing. The label-copy
    // feature files under one specific label id, so it must NOT drag along
    // every other label the message happens to carry.
    if item.target_label_id == "INBOX" {
        // Union of message- and thread-level labels: a label applied in-app
        // lives only in threads.label_ids until the next full message sync.
        let thread_label_ids = store.get_thread_label_ids_for_message(item.source_account_id, &item.message_id)?;
        let mut carried: Vec<String> = Vec::new();
        for l in source_label_ids.iter().flatten().chain(thread_label_ids.iter().flatten()) {
            if !carried.contains(l) {
                carried.push(l.clone());
            }
        }
        for src in source_user_labels(store, item.source_account_id, &carried)? {
            labels.push(resolve_carried_label(store, target.as_ref(), item.target_account_id, &src, cache, created_in)?);
        }
    }
    let inserted = target.insert_message(&raw, &labels)?;
    store.mark_transfer_done(item.id, Some(&inserted))?;
    Ok(())
}

struct SourceLabel {
    name: String,
    color: Option<String>,
}

/// The source message's own user labels (Gmail ids beginning with `Label_`),
/// paired with the name + background color the local store holds for each, ready
/// to recreate on another account. Labels whose metadata isn't in the local store
/// are dropped — we can't recreate a label we can't name.
fn source_user_labels(store: &Store, source_account_id: i64, label_ids: &[String]) -> Result<Vec<SourceLabel>> {
    let user_ids: Vec<&String> = label_ids.iter().filter(|l| l.starts_with("Label_")).collect();
    if user_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = store.list_label_rows(source_account_id)?;
    Ok(user_ids
        .into_iter()
        .filter_map(|id| rows.iter().find(|r| &r.id == id && r.kind == LabelType::User))
        .map(|r| SourceLabel { name: r.name.clone(), color: r.color.clone() })
        .collect())
}

/// Resolve — creating at most once per run — the target-account label matching a
/// carried source label. Caches by name so a thread's messages that share a label
/// don't each create it, and records accounts that gained a new label so the
/// caller can refresh their local label list afterwards.
fn resolve_carried_label(
    store: &Store,
    target: &dyn GmailApi,
    target_account_id: i64,
    src: &SourceLabel,
    cache: &mut HashMap<(i64, String), String>,
    created_in: &mut BTreeSet<i64>,
) -> Result<String> {
    let key = (target_account_id, src.name.clone());
    if let Some(cached) = cache.get(&key) {
        return Ok(cached.clone());
    }
    let pre_existing =
        store.list_label_rows(target_account_id)?.iter().any(|l| l.kind == LabelType::User && l.name == src.name);
    let id = resolve_target_label_id(store, target, target_account_id, &src.name, label_color_pair(src.color.as_deref()))?;
    if !pre_existing {
        created_in.insert(target_account_id);
    }
    cache.insert(key, id.clone());
    Ok(id)
}

/// A 'label' row adds target_label_id to a message that already lives in the
/// target account — the mail was copied there earlier under a different label, so
/// we must NOT import it again. We reuse the recorded target-side id when we have
/// it; otherwise we locate the existing copy by its RFC-822 Message-ID (which
/// survives the raw-MIME import) and remember it for next time.
fn apply_label_to_existing_copy(store: &Store, client_for: &dyn Fn(i64) -> Arc<dyn GmailApi>, item: &TransferRow) -> Result<()> {
    let source = client_for(item.source_account_id);
    let target = client_for(item.target_account_id);
    let mut target_message_id = item.target_message_id.clone();
    if target_message_id.is_none() {
        if let Some(rfc822) = source.get_rfc822_message_id(&item.message_id)? {
            target_message_id = target.find_message_id_by_rfc822(&rfc822)?;
        }
        if let Some(found) = &target_message_id {
            store.set_target_message_id(item.id, found)?;
        }
    }
    let Some(target_message_id) = target_message_id else {
        anyhow::bail!("could not locate the existing copy in the target account to label it");
    };
    target.modify_message(&target_message_id, std::slice::from_ref(&item.target_label_id), &[])?;
    store.mark_transfer_done(item.id, None)?;
    Ok(())
}

/// Convenience for callers without a transfer-done hook.
pub fn drain_transfers(store: &Store, client_for: &dyn Fn(i64) -> Arc<dyn GmailApi>, notify: Notify<'_>) -> Result<()> {
    process_transfers(store, client_for, notify, now_ms(), None, None)
}

#[cfg(test)]
mod tests {
    use gn_core::types::{ConnectionState, MessageRow};
    use gn_google::GoogleResult;
    use gn_google::error::GoogleError;
    use gn_google::gmail::api_types::{GmailApiLabel, GmailLabelBody};
    use gn_store::LabelUpsert;
    use gn_store::transfers::EnqueueTransfer;
    use parking_lot::Mutex;

    use super::*;
    use crate::testutil::{account, store, thread};

    type Log = Arc<Mutex<Vec<String>>>;

    /// A transfer-capable Gmail fake for one account; logs every call.
    struct Fake {
        id: i64,
        log: Log,
        fail_raw: bool,
        insert_id: &'static str,
        rfc822: Option<&'static str>,
        found: Option<(&'static str, &'static str)>,
        created_label: &'static str,
    }

    impl Fake {
        fn new(id: i64, log: &Log) -> Self {
            Self { id, log: log.clone(), fail_raw: false, insert_id: "new", rfc822: None, found: None, created_label: "Label_TGT" }
        }
    }

    impl GmailApi for Fake {
        fn get_message_raw(&self, id: &str) -> GoogleResult<String> {
            self.log.lock().push(format!("raw:{}:{id}", self.id));
            if self.fail_raw { Err(GoogleError::other("boom")) } else { Ok("RAW64".into()) }
        }
        fn insert_message(&self, raw: &str, labels: &[String]) -> GoogleResult<String> {
            self.log.lock().push(format!("ins:{}:{raw}:{}", self.id, labels.join(",")));
            Ok(self.insert_id.into())
        }
        fn create_label(&self, body: &GmailLabelBody) -> GoogleResult<GmailApiLabel> {
            let color = body.color.as_ref().map_or("nocolor".to_owned(), |c| format!("{}/{}", c.background_color, c.text_color));
            self.log.lock().push(format!("mk:{}:{}:{color}", self.id, body.name));
            Ok(GmailApiLabel {
                id: self.created_label.into(),
                name: body.name.clone(),
                kind: gn_core::types::LabelType::User,
                color: None,
                label_list_visibility: None,
                message_list_visibility: None,
            })
        }
        fn modify_message(&self, id: &str, add: &[String], remove: &[String]) -> GoogleResult<()> {
            self.log.lock().push(format!("mod:{}:{id}:+{}:-{}", self.id, add.join(","), remove.join(",")));
            Ok(())
        }
        fn get_rfc822_message_id(&self, _id: &str) -> GoogleResult<Option<String>> {
            Ok(self.rfc822.map(str::to_owned))
        }
        fn find_message_id_by_rfc822(&self, rfc822: &str) -> GoogleResult<Option<String>> {
            Ok(self.found.filter(|(r, _)| *r == rfc822).map(|(_, id)| id.to_owned()))
        }
    }

    fn clients(log: &Log) -> impl Fn(i64) -> Arc<dyn GmailApi> + '_ {
        move |id| Arc::new(Fake::new(id, log)) as Arc<dyn GmailApi>
    }

    fn transfer(a: i64, b: i64, message: &str, label: &str, unread: bool, kind: TransferKind, target_message: Option<&str>) -> EnqueueTransfer {
        EnqueueTransfer {
            source_account_id: a,
            target_account_id: b,
            message_id: message.into(),
            thread_subject: "Hello".into(),
            target_label_id: label.into(),
            unread,
            kind,
            target_message_id: target_message.map(str::to_owned),
        }
    }

    fn seed(s: &Store) -> (i64, i64) {
        let a = account(s, "personal@x.com");
        let b = account(s, "work@x.com");
        s.enqueue_transfers(&[transfer(a, b, "m1", "INBOX", true, TransferKind::Copy, None)]).unwrap();
        (a, b)
    }

    fn message(id: &str, labels: &[&str]) -> MessageRow {
        MessageRow {
            id: id.into(),
            thread_id: "t1".into(),
            from: "sender@x.com".into(),
            to: "personal@x.com".into(),
            cc: String::new(),
            subject: "Hello".into(),
            date: 500,
            header_date: None,
            message_id_header: format!("<{id}@x.com>"),
            references_header: String::new(),
            body_html: None,
            body_text: None,
            attachments: vec![],
            label_ids: labels.iter().map(|l| (*l).to_owned()).collect(),
        }
    }

    fn user_label(id: &str, name: &str, color: Option<&str>) -> LabelUpsert {
        LabelUpsert {
            id: id.into(),
            name: name.into(),
            kind: LabelType::User,
            color: color.map(str::to_owned),
            label_list_visibility: None,
            message_list_visibility: None,
        }
    }

    fn run(s: &Store, log: &Log) {
        process_transfers(s, &clients(log), &|| {}, 1000, None, None).unwrap();
    }

    fn only_with(log: &Log, prefix: &str) -> Vec<String> {
        log.lock().iter().filter(|l| l.starts_with(prefix)).cloned().collect()
    }

    #[test]
    fn fetches_raw_from_source_and_inserts_into_target_with_labels() {
        let s = store();
        let (a, b) = seed(&s);
        let log = Log::default();
        run(&s, &log);
        assert_eq!(*log.lock(), [format!("raw:{a}:m1"), format!("ins:{b}:RAW64:INBOX,UNREAD,CATEGORY_PERSONAL")]);
        assert!(s.list_active_transfers().unwrap().is_empty()); // done rows are not active
    }

    #[test]
    fn preserves_the_source_category_label_so_the_copy_lands_in_a_gmail_tab() {
        let s = store();
        let (a, b) = seed(&s);
        s.upsert_messages(a, &[message("m1", &["INBOX", "CATEGORY_UPDATES"])]).unwrap();
        let log = Log::default();
        run(&s, &log);
        assert_eq!(*log.lock(), [format!("raw:{a}:m1"), format!("ins:{b}:RAW64:INBOX,UNREAD,CATEGORY_UPDATES")]);
    }

    #[test]
    fn falls_back_to_category_personal_when_the_source_has_no_category_label() {
        let s = store();
        let (a, b) = seed(&s);
        s.upsert_messages(a, &[message("m1", &["INBOX"])]).unwrap();
        let log = Log::default();
        run(&s, &log);
        assert_eq!(*log.lock(), [format!("raw:{a}:m1"), format!("ins:{b}:RAW64:INBOX,UNREAD,CATEGORY_PERSONAL")]);
    }

    #[test]
    fn invokes_on_done_with_the_completed_item_after_a_successful_insert() {
        let s = store();
        let (_, b) = seed(&s);
        let log = Log::default();
        let done = Mutex::new(Vec::<TransferRow>::new());
        process_transfers(&s, &clients(&log), &|| {}, 1000, Some(&|item| done.lock().push(item.clone())), None).unwrap();
        let done = done.lock();
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].message_id, "m1");
        assert_eq!(done[0].target_account_id, b);
    }

    fn failing_clients(log: &Log) -> impl Fn(i64) -> Arc<dyn GmailApi> + '_ {
        move |id| Arc::new(Fake { fail_raw: true, ..Fake::new(id, log) }) as Arc<dyn GmailApi>
    }

    #[test]
    fn does_not_invoke_on_done_when_the_copy_fails() {
        let s = store();
        seed(&s);
        let done = Mutex::new(0);
        let log = Log::default();
        process_transfers(&s, &failing_clients(&log), &|| {}, 1000, Some(&|_| *done.lock() += 1), None).unwrap();
        assert_eq!(*done.lock(), 0);
    }

    #[test]
    fn failures_back_off_and_eventually_stick_as_failed_and_interrupted_copies_recover_as_failed() {
        let s = store();
        seed(&s);
        let log = Log::default();
        process_transfers(&s, &failing_clients(&log), &|| {}, 1000, None, None).unwrap();
        let row = s.list_active_transfers().unwrap().remove(0);
        assert_eq!(row.state, gn_core::types::TransferState::Pending); // first failure -> retry scheduled
        assert_eq!(row.attempts, 1);
        for _ in 0..5 {
            s.with_conn(|c| c.execute("UPDATE transfers SET next_attempt_at = 0", [])).unwrap();
            process_transfers(&s, &failing_clients(&log), &|| {}, 1000, None, None).unwrap();
        }
        assert_eq!(s.list_active_transfers().unwrap()[0].state, gn_core::types::TransferState::Failed);

        s.with_conn(|c| c.execute("UPDATE transfers SET state = 'copying'", [])).unwrap();
        assert_eq!(s.recover_interrupted_transfers().unwrap(), 1);
        assert_eq!(s.list_active_transfers().unwrap()[0].state, gn_core::types::TransferState::Failed);
    }

    #[test]
    fn holds_a_transfer_while_the_source_or_target_account_needs_reconnect() {
        let s = store();
        let (a, _) = seed(&s);
        s.set_connection_state(a, ConnectionState::ReconnectNeeded).unwrap();
        let log = Log::default();
        run(&s, &log);
        assert!(log.lock().is_empty());
        let row = &s.list_active_transfers().unwrap()[0];
        assert_eq!(row.state, gn_core::types::TransferState::Pending);
        assert_eq!(row.attempts, 0);
    }

    #[test]
    fn copy_rows_record_the_inserted_target_message_id_for_later_label_reuse() {
        let s = store();
        let (a, b) = seed(&s);
        let log = Log::default();
        let clients = |id| Arc::new(Fake { insert_id: "tgt-42", ..Fake::new(id, &log) }) as Arc<dyn GmailApi>;
        process_transfers(&s, &clients, &|| {}, 1000, None, None).unwrap();
        let recorded: String = s
            .with_conn(|c| {
                c.query_row(
                    "SELECT target_message_id FROM transfers WHERE source_account_id=? AND target_account_id=?",
                    (a, b),
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert_eq!(recorded, "tgt-42");
    }

    #[test]
    fn label_rows_add_the_label_to_the_recorded_target_copy_without_importing() {
        let s = store();
        let a = account(&s, "personal@x.com");
        let b = account(&s, "work@x.com");
        s.enqueue_transfers(&[transfer(a, b, "m1", "Y", false, TransferKind::Label, Some("tgt-9"))]).unwrap();
        let log = Log::default();
        run(&s, &log);
        assert_eq!(*log.lock(), [format!("mod:{b}:tgt-9:+Y:-")]);
        assert!(s.list_active_transfers().unwrap().is_empty());
    }

    #[test]
    fn label_rows_without_a_recorded_id_locate_the_copy_by_message_id_and_backfill_it() {
        let s = store();
        let a = account(&s, "personal@x.com");
        let b = account(&s, "work@x.com");
        s.enqueue_transfers(&[transfer(a, b, "m1", "Y", false, TransferKind::Label, None)]).unwrap();
        let log = Log::default();
        let clients = |id| {
            let f = if id == a {
                Fake { rfc822: Some("<m1@src>"), ..Fake::new(id, &log) }
            } else {
                Fake { found: Some(("<m1@src>", "found-tgt")), ..Fake::new(id, &log) }
            };
            Arc::new(f) as Arc<dyn GmailApi>
        };
        process_transfers(&s, &clients, &|| {}, 1000, None, None).unwrap();
        assert_eq!(*log.lock(), [format!("mod:{b}:found-tgt:+Y:-")]);
        let recorded: String =
            s.with_conn(|c| c.query_row("SELECT target_message_id FROM transfers WHERE message_id='m1'", [], |r| r.get(0))).unwrap();
        assert_eq!(recorded, "found-tgt"); // backfilled for next time
    }

    #[test]
    fn label_rows_fail_cleanly_when_the_existing_copy_cannot_be_located() {
        let s = store();
        let a = account(&s, "personal@x.com");
        let b = account(&s, "work@x.com");
        s.enqueue_transfers(&[transfer(a, b, "m1", "Y", false, TransferKind::Label, None)]).unwrap();
        let log = Log::default();
        let clients = |id| Arc::new(Fake { rfc822: Some("<m1@src>"), ..Fake::new(id, &log) }) as Arc<dyn GmailApi>;
        process_transfers(&s, &clients, &|| {}, 1000, None, None).unwrap(); // not found in target
        let row = &s.list_active_transfers().unwrap()[0];
        assert_eq!(row.state, gn_core::types::TransferState::Pending); // first failure retries
        assert!(row.last_error.as_deref().unwrap().contains("locate the existing copy"));
    }

    #[test]
    fn carries_the_source_message_user_labels_to_the_target_creating_them_by_name_and_color() {
        let s = store();
        let (a, b) = seed(&s);
        s.replace_labels(a, &[user_label("Label_5", "Work", Some("#4a86e8"))]).unwrap();
        s.upsert_messages(a, &[message("m1", &["INBOX", "Label_5"])]).unwrap();
        let log = Log::default();
        run(&s, &log);
        assert_eq!(
            *log.lock(),
            [
                format!("raw:{a}:m1"),
                format!("mk:{b}:Work:#4a86e8/#ffffff"),
                format!("ins:{b}:RAW64:INBOX,UNREAD,CATEGORY_PERSONAL,Label_TGT"),
            ]
        );
    }

    #[test]
    fn carries_a_thread_level_user_label_the_message_row_lacks() {
        let s = store();
        let (a, _) = seed(&s);
        s.replace_labels(a, &[user_label("Label_9", "Klanten", Some("#16a766"))]).unwrap();
        // The message row has NO user label; the thread carries it — exactly how the
        // app stores an in-app label apply (threads.label_ids only, not messages).
        s.upsert_messages(a, &[message("m1", &["INBOX"])]).unwrap();
        s.upsert_thread(a, &thread("t1", 500, true, &["INBOX", "Label_9"])).unwrap();
        let log = Log::default();
        run(&s, &log);
        assert_eq!(only_with(&log, "mk:").len(), 1);
        assert!(only_with(&log, "ins:")[0].ends_with("INBOX,UNREAD,CATEGORY_PERSONAL,Label_TGT"));
    }

    #[test]
    fn creates_a_shared_user_label_only_once_across_a_thread_moved_in_one_run() {
        let s = store();
        let (a, b) = seed(&s); // enqueues m1
        s.enqueue_transfers(&[transfer(a, b, "m2", "INBOX", true, TransferKind::Copy, None)]).unwrap();
        s.replace_labels(a, &[user_label("Label_5", "Work", Some("#4a86e8"))]).unwrap();
        s.upsert_messages(a, &[message("m1", &["INBOX", "Label_5"]), message("m2", &["INBOX", "Label_5"])]).unwrap();
        let log = Log::default();
        run(&s, &log);
        assert_eq!(only_with(&log, "mk:").len(), 1); // created once, reused for the second message
        assert_eq!(
            only_with(&log, "ins:"),
            [
                format!("ins:{b}:RAW64:INBOX,UNREAD,CATEGORY_PERSONAL,Label_TGT"),
                format!("ins:{b}:RAW64:INBOX,UNREAD,CATEGORY_PERSONAL,Label_TGT"),
            ]
        );
    }

    #[test]
    fn reports_accounts_that_gained_a_label_once_the_queue_drains() {
        let s = store();
        let (a, b) = seed(&s);
        s.replace_labels(a, &[user_label("Label_5", "Work", None)]).unwrap();
        s.upsert_messages(a, &[message("m1", &["INBOX", "Label_5"])]).unwrap();
        let log = Log::default();
        let changed = Mutex::new(Vec::<i64>::new());
        process_transfers(&s, &clients(&log), &|| {}, 1000, None, Some(&|id| changed.lock().push(id))).unwrap();
        assert_eq!(*changed.lock(), [b]);
    }

    #[test]
    fn does_not_carry_other_user_labels_on_the_label_copy_path() {
        let s = store();
        let a = account(&s, "personal@x.com");
        let b = account(&s, "work@x.com");
        s.enqueue_transfers(&[transfer(a, b, "m1", "Label_dragged", false, TransferKind::Copy, None)]).unwrap();
        s.replace_labels(a, &[user_label("Label_5", "Work", Some("#4a86e8"))]).unwrap();
        s.upsert_messages(a, &[message("m1", &["INBOX", "Label_5"])]).unwrap();
        let log = Log::default();
        run(&s, &log);
        // only the dragged label, no create, no carry
        assert_eq!(only_with(&log, "ins:"), [format!("ins:{b}:RAW64:Label_dragged,CATEGORY_PERSONAL")]);
        assert!(only_with(&log, "mk:").is_empty());
    }

    #[test]
    fn does_not_carry_star_or_importance_system_markers_when_moving_mail() {
        let s = store();
        let (a, b) = seed(&s);
        s.upsert_messages(a, &[message("m1", &["INBOX", "STARRED", "IMPORTANT"])]).unwrap();
        let log = Log::default();
        run(&s, &log);
        assert_eq!(only_with(&log, "ins:"), [format!("ins:{b}:RAW64:INBOX,UNREAD,CATEGORY_PERSONAL")]);
        assert!(only_with(&log, "mk:").is_empty());
    }

    #[test]
    fn claim_respects_next_attempt_at() {
        let s = store();
        seed(&s);
        s.with_conn(|c| c.execute("UPDATE transfers SET next_attempt_at = 5000", [])).unwrap();
        assert!(s.claim_next_transfer(1000).unwrap().is_none());
        assert!(s.claim_next_transfer(6000).unwrap().is_some());
    }

    #[test]
    fn drain_transfers_uses_the_wall_clock() {
        let s = store();
        seed(&s);
        let log = Log::default();
        drain_transfers(&s, &clients(&log), &|| {}).unwrap();
        assert_eq!(only_with(&log, "ins:").len(), 1);
    }
}
