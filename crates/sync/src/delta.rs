//! Incremental sync via Gmail's history API. On first run (no stored historyId)
//! falls back to a full inbox baseline; otherwise pages through history records
//! since the last seen historyId, applying label add/remove deltas directly and
//! refetching threads that gained/lost messages or aren't yet known locally.
//! Also detects newly-arrived inbox messages (for notifications) and recovers
//! by re-baselining if the history cursor has expired (404 from Gmail).

use std::collections::HashSet;

use gn_google::gmail::api_types::GmailHistoryRecord;
use gn_google::gmail::mapping::map_thread;
use gn_store::Store;

use crate::inbox::refresh_inbox;
use crate::{GmailApi, Notify, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewInboxMessage {
    pub thread_id: String,
    pub message_id: String,
    pub from: String,
    pub subject: String,
    pub snippet: String,
    /// Epoch ms the message arrived (Gmail internalDate). Used to suppress the
    /// startup "backlog flood" — stale mail never notifies.
    pub date: i64,
    /// Gmail label ids on the message, so the notifier can skip marketing/social
    /// categories (CATEGORY_PROMOTIONS / CATEGORY_SOCIAL).
    pub label_ids: Vec<String>,
}

fn baseline(store: &Store, account_id: i64, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    let profile = client.get_profile()?;
    if let Some(history_id) = profile.history_id.filter(|h| !h.is_empty()) {
        store.set_history_id(account_id, &history_id)?;
    }
    refresh_inbox(store, account_id, client, notify)
}

/// Runs one delta pass. `on_new_mail` fires per new inbox message as soon as its
/// thread is stored; the same messages are returned at the end.
pub fn run_delta(
    store: &Store,
    account_id: i64,
    client: &dyn GmailApi,
    notify: Notify<'_>,
    on_new_mail: Option<&dyn Fn(&NewInboxMessage)>,
) -> Result<Vec<NewInboxMessage>> {
    let state = store.get_sync_state(account_id)?;
    let Some(start_history_id) = state.history_id else {
        baseline(store, account_id, client, notify)?;
        return Ok(Vec::new());
    };

    let mut records: Vec<GmailHistoryRecord> = Vec::new();
    let mut page_token: Option<String> = None;
    let latest_history_id = loop {
        match client.list_history(&start_history_id, page_token.as_deref()) {
            Ok(page) => {
                records.extend(page.history.unwrap_or_default());
                page_token = page.next_page_token.filter(|t| !t.is_empty());
                if page_token.is_none() {
                    break page.history_id;
                }
            }
            Err(e) if e.status == Some(404) => {
                baseline(store, account_id, client, notify)?;
                return Ok(Vec::new());
            }
            Err(e) => return Err(e.into()),
        }
    };

    let mut to_refetch: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut refetch = |thread_id: &str| {
        if seen.insert(thread_id.to_owned()) {
            to_refetch.push(thread_id.to_owned());
        }
    };
    // (thread id, message id) of messages that landed in the inbox.
    let mut added_inbox: Vec<(String, String)> = Vec::new();
    for rec in &records {
        for change in rec.labels_added.iter().flatten() {
            let thread_id = &change.message.thread_id;
            if store.get_thread(account_id, thread_id)?.is_some() {
                store.set_thread_labels(account_id, thread_id, &change.label_ids, &[])?;
            } else {
                refetch(thread_id);
            }
        }
        for change in rec.labels_removed.iter().flatten() {
            let thread_id = &change.message.thread_id;
            if store.get_thread(account_id, thread_id)?.is_some() {
                store.set_thread_labels(account_id, thread_id, &[], &change.label_ids)?;
            } else {
                refetch(thread_id);
            }
        }
        for added in rec.messages_added.iter().flatten() {
            let message = &added.message;
            refetch(&message.thread_id);
            let labels = message.label_ids.as_deref().unwrap_or_default();
            if labels.iter().any(|l| l == "INBOX") && !labels.iter().any(|l| l == "DRAFT") {
                added_inbox.push((message.thread_id.clone(), message.id.clone()));
            }
        }
        for deleted in rec.messages_deleted.iter().flatten() {
            refetch(&deleted.message.thread_id);
        }
    }

    let inbox_thread_ids: HashSet<&str> = added_inbox.iter().map(|(t, _)| t.as_str()).collect();
    // Threads with new inbox mail first (stable: insertion order otherwise).
    to_refetch.sort_by_key(|t| !inbox_thread_ids.contains(t.as_str()));

    let mut news = Vec::new();
    for thread_id in &to_refetch {
        match client.get_thread_full(thread_id) {
            Ok(full) => {
                let (thread, messages) = map_thread(&full);
                store.upsert_thread(account_id, &thread)?;
                store.upsert_messages(account_id, &messages)?;
                for (_, message_id) in added_inbox.iter().filter(|(t, _)| t == thread_id) {
                    let m = messages.iter().find(|m| &m.id == message_id);
                    let item = NewInboxMessage {
                        thread_id: thread_id.clone(),
                        message_id: message_id.clone(),
                        from: m.map_or_else(|| thread.participants.clone(), |m| m.from.clone()),
                        subject: m.map_or_else(|| thread.subject.clone(), |m| m.subject.clone()),
                        snippet: thread.snippet.clone(),
                        date: m.map_or(thread.last_message_at, |m| m.date),
                        label_ids: m.map_or_else(|| thread.label_ids.clone(), |m| m.label_ids.clone()),
                    };
                    if let Some(cb) = on_new_mail {
                        cb(&item);
                    }
                    news.push(item);
                }
            }
            Err(e) if e.status == Some(404) => store.delete_thread_rows(account_id, thread_id)?,
            Err(e) => return Err(e.into()),
        }
    }

    store.set_history_id(account_id, &latest_history_id)?;
    if !records.is_empty() {
        notify();
    }
    Ok(news)
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use gn_core::settings::InboxType;
    use gn_google::GoogleResult;
    use gn_google::error::GoogleError;
    use gn_google::gmail::api_types::{
        GmailApiMessage, GmailApiThread, GmailHistoryLabelChange, GmailHistoryMessage, GmailHistoryMessageStub,
        GmailHistoryResponse, GmailProfile, GmailThreadStub,
    };
    use parking_lot::Mutex;

    use super::*;
    use crate::testutil::{account, store, strings, thread, thread_full, thread_metadata};

    struct Fake {
        pages: Mutex<VecDeque<GmailHistoryResponse>>,
        expired: bool,
        full: Option<GmailApiThread>,
        fetch_order: Mutex<Vec<String>>,
    }

    impl Fake {
        fn pages(pages: Vec<GmailHistoryResponse>) -> Self {
            Self { pages: Mutex::new(pages.into()), expired: false, full: None, fetch_order: Mutex::default() }
        }
        fn expired() -> Self {
            Self { expired: true, ..Self::pages(vec![]) }
        }
        fn with_full(mut self, full: GmailApiThread) -> Self {
            self.full = Some(full);
            self
        }
    }

    impl GmailApi for Fake {
        fn get_profile(&self) -> GoogleResult<GmailProfile> {
            Ok(GmailProfile { email_address: "me@example.com".into(), history_id: Some("500".into()) })
        }
        fn list_history(&self, _start: &str, _page: Option<&str>) -> GoogleResult<GmailHistoryResponse> {
            if self.expired {
                return Err(GoogleError::http(404, "expired"));
            }
            Ok(self.pages.lock().pop_front().expect("unexpected extra history page"))
        }
        fn list_inbox_threads(&self, _max: u32) -> GoogleResult<Vec<GmailThreadStub>> {
            Ok(vec![])
        }
        fn get_thread_metadata(&self, _id: &str) -> GoogleResult<GmailApiThread> {
            Ok(thread_metadata())
        }
        fn get_thread_full(&self, id: &str) -> GoogleResult<GmailApiThread> {
            self.fetch_order.lock().push(id.to_owned());
            Ok(self.full.clone().unwrap_or_else(|| GmailApiThread {
                id: id.to_owned(),
                messages: Some(vec![GmailApiMessage { id: "m1".into(), thread_id: id.to_owned(), ..Default::default() }]),
            }))
        }
    }

    fn stub(id: &str, thread_id: &str, labels: &[&str]) -> GmailHistoryMessageStub {
        GmailHistoryMessageStub {
            id: id.into(),
            thread_id: thread_id.into(),
            label_ids: if labels.is_empty() { None } else { Some(strings(labels)) },
        }
    }

    fn added(id: &str, thread_id: &str, labels: &[&str]) -> GmailHistoryMessage {
        GmailHistoryMessage { message: stub(id, thread_id, labels) }
    }

    fn page(history_id: &str, records: Vec<GmailHistoryRecord>) -> GmailHistoryResponse {
        GmailHistoryResponse { history: Some(records), next_page_token: None, history_id: history_id.into() }
    }

    fn record(id: &str) -> GmailHistoryRecord {
        GmailHistoryRecord { id: id.into(), ..Default::default() }
    }

    fn seeded() -> (Store, i64) {
        let s = store();
        let a = account(&s, "me@example.com");
        s.set_history_id(a, "100").unwrap();
        (s, a)
    }

    #[test]
    fn first_run_baselines_from_the_profile_history_id_and_does_a_full_refresh() {
        let s = store();
        let a = account(&s, "me@example.com");
        let news = run_delta(&s, a, &Fake::pages(vec![]), &|| {}, None).unwrap();
        assert_eq!(s.get_sync_state(a).unwrap().history_id.as_deref(), Some("500"));
        assert!(news.is_empty());
    }

    #[test]
    fn messages_added_upserts_the_thread_and_reports_new_inbox_mail() {
        let (s, a) = seeded();
        let rec = GmailHistoryRecord {
            messages_added: Some(vec![added("m-new", "t1", &["INBOX", "UNREAD"])]),
            ..record("150")
        };
        let news = run_delta(&s, a, &Fake::pages(vec![page("200", vec![rec])]), &|| {}, None).unwrap();
        assert!(s.get_thread(a, "t1").unwrap().is_some());
        assert_eq!(s.get_sync_state(a).unwrap().history_id.as_deref(), Some("200"));
        assert_eq!(news.len(), 1);
        assert_eq!(news[0].thread_id, "t1");
    }

    #[test]
    fn messages_added_fetches_full_bodies_so_delta_mail_is_locally_searchable() {
        let (s, a) = seeded();
        let rec = GmailHistoryRecord {
            messages_added: Some(vec![added("m2", "t1", &["INBOX", "UNREAD"])]),
            ..record("150")
        };
        let fake = Fake::pages(vec![page("200", vec![rec])]).with_full(thread_full());
        run_delta(&s, a, &fake, &|| {}, None).unwrap();
        let messages = s.get_messages(a, "t1").unwrap();
        assert!(!messages.is_empty());
        assert!(messages.iter().any(|m| m.body_text.is_some() || m.body_html.is_some()));
    }

    #[test]
    fn labels_removed_inbox_drops_the_thread_from_the_inbox_without_a_fetch() {
        let (s, a) = seeded();
        s.upsert_thread(a, &thread("t9", 5, false, &["INBOX"])).unwrap();
        let rec = GmailHistoryRecord {
            labels_removed: Some(vec![GmailHistoryLabelChange { message: stub("m9", "t9", &[]), label_ids: strings(&["INBOX"]) }]),
            ..record("150")
        };
        let fake = Fake::pages(vec![page("200", vec![rec])]);
        run_delta(&s, a, &fake, &|| {}, None).unwrap();
        let ids: Vec<String> = s.list_threads(a, 50, 0, InboxType::Default).unwrap().into_iter().map(|t| t.id).collect();
        assert!(!ids.contains(&"t9".to_owned()));
        assert!(fake.fetch_order.lock().is_empty());
    }

    #[test]
    fn labels_added_for_a_thread_with_no_local_row_refetches_it_instead_of_dropping_the_change() {
        let (s, a) = seeded();
        let rec = GmailHistoryRecord {
            labels_added: Some(vec![GmailHistoryLabelChange { message: stub("mX", "t1", &[]), label_ids: strings(&["INBOX"]) }]),
            ..record("150")
        };
        run_delta(&s, a, &Fake::pages(vec![page("200", vec![rec])]), &|| {}, None).unwrap();
        assert!(s.get_thread(a, "t1").unwrap().is_some());
    }

    #[test]
    fn labels_added_for_a_known_thread_is_applied_locally() {
        let (s, a) = seeded();
        s.upsert_thread(a, &thread("t9", 5, false, &["INBOX"])).unwrap();
        let rec = GmailHistoryRecord {
            labels_added: Some(vec![GmailHistoryLabelChange { message: stub("m9", "t9", &[]), label_ids: strings(&["UNREAD"]) }]),
            ..record("150")
        };
        let fake = Fake::pages(vec![page("200", vec![rec])]);
        run_delta(&s, a, &fake, &|| {}, None).unwrap();
        assert!(s.get_thread(a, "t9").unwrap().unwrap().unread);
        assert!(fake.fetch_order.lock().is_empty());
    }

    #[test]
    fn expired_history_404_rebaselines_instead_of_failing() {
        let (s, a) = seeded();
        let news = run_delta(&s, a, &Fake::expired(), &|| {}, None).unwrap();
        assert!(news.is_empty());
        assert_eq!(s.get_sync_state(a).unwrap().history_id.as_deref(), Some("500"));
    }

    #[test]
    fn follows_next_page_tokens_and_keeps_the_last_history_id() {
        let (s, a) = seeded();
        let first = GmailHistoryResponse {
            history: Some(vec![]),
            next_page_token: Some("p2".into()),
            history_id: "150".into(),
        };
        let last = page("200", vec![]);
        run_delta(&s, a, &Fake::pages(vec![first, last]), &|| {}, None).unwrap();
        assert_eq!(s.get_sync_state(a).unwrap().history_id.as_deref(), Some("200"));
    }

    #[test]
    fn a_thread_deleted_on_the_server_is_removed_locally() {
        struct Gone;
        impl GmailApi for Gone {
            fn list_history(&self, _s: &str, _p: Option<&str>) -> GoogleResult<GmailHistoryResponse> {
                let rec = GmailHistoryRecord {
                    messages_deleted: Some(vec![added("m1", "t9", &[])]),
                    ..record("150")
                };
                Ok(page("200", vec![rec]))
            }
            fn get_thread_full(&self, _id: &str) -> GoogleResult<GmailApiThread> {
                Err(GoogleError::http(404, "gone"))
            }
        }
        let (s, a) = seeded();
        s.upsert_thread(a, &thread("t9", 5, false, &["INBOX"])).unwrap();
        run_delta(&s, a, &Gone, &|| {}, None).unwrap();
        assert!(s.get_thread(a, "t9").unwrap().is_none());
    }

    #[test]
    fn a_new_inbox_thread_is_fetched_first_and_notified_incrementally() {
        let (s, a) = seeded();
        s.set_history_id(a, "1").unwrap();
        let records = vec![
            GmailHistoryRecord {
                labels_added: Some(vec![GmailHistoryLabelChange {
                    message: stub("m0", "labelOnly", &[]),
                    label_ids: strings(&["IMPORTANT"]),
                }]),
                ..record("h1")
            },
            GmailHistoryRecord { messages_added: Some(vec![added("m1", "newmail", &["INBOX"])]), ..record("h2") },
        ];
        let fake = Fake::pages(vec![page("2", records)]);
        let notified = Mutex::new(Vec::<String>::new());
        let on_new = |n: &NewInboxMessage| notified.lock().push(n.thread_id.clone());
        let news = run_delta(&s, a, &fake, &|| {}, Some(&on_new)).unwrap();

        assert_eq!(fake.fetch_order.lock()[0], "newmail"); // inbox thread refetched before the label-only one
        assert_eq!(*notified.lock(), ["newmail"]); // incremental callback fired for the new message
        assert_eq!(news.iter().map(|n| n.thread_id.as_str()).collect::<Vec<_>>(), ["newmail"]);
    }

    #[test]
    fn drafts_never_count_as_new_inbox_mail() {
        let (s, a) = seeded();
        let rec = GmailHistoryRecord {
            messages_added: Some(vec![added("m1", "t1", &["INBOX", "DRAFT"])]),
            ..record("150")
        };
        let news = run_delta(&s, a, &Fake::pages(vec![page("200", vec![rec])]), &|| {}, None).unwrap();
        assert!(news.is_empty());
    }
}
