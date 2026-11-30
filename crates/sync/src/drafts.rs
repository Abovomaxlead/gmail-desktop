//! Draft lifecycle sync: create/update a Gmail draft from a compose payload
//! (MIME-encoded and sent to the API before the local drafts table is updated),
//! refresh the full local draft list from Gmail, and discard drafts both
//! remotely and locally (tolerating a remote delete failure if the draft is
//! already gone).

use std::collections::HashMap;

use gn_core::address::split_addresses;
use gn_core::types::{ComposePayload, DraftRow};
use gn_google::gmail::mapping::map_message;
use gn_google::gmail::mime::{build_mime, to_raw_base64url};
use gn_store::{Store, now_ms};

use crate::{GmailApi, Notify, Result};

/// Creates (`draft_id == None`) or updates the Gmail draft, then stores the
/// mapping locally. Returns the (possibly new) draft id.
pub fn save_draft(
    store: &Store,
    account_id: i64,
    draft_id: Option<&str>,
    payload: &ComposePayload,
    client: &dyn GmailApi,
    notify: Notify<'_>,
) -> Result<String> {
    let raw = to_raw_base64url(&build_mime(payload));
    let thread_id = payload.thread_id.as_deref();
    let id = match draft_id {
        Some(existing) => client.update_draft(existing, &raw, thread_id)?,
        None => client.create_draft(&raw, thread_id)?,
    };
    let stored = ComposePayload { draft_id: Some(id.clone()), ..payload.clone() };
    store.upsert_draft_row(account_id, &DraftRow { draft_id: id.clone(), payload: stored, updated_at: now_ms() })?;
    notify();
    Ok(id)
}

pub fn refresh_drafts(store: &Store, account_id: i64, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    let snapshot_at = now_ms();
    let stubs = client.list_drafts()?;
    // Labels picked in the composer live only in the local row: they are applied
    // via messages.modify after the send, so there is no header for them and
    // Gmail's stored draft MIME cannot round-trip them. Rebuilding the payload
    // from that MIME would therefore silently drop the user's choice, so carry
    // it forward from whatever we already have locally.
    let mut local_label_ids: HashMap<String, Vec<String>> = HashMap::new();
    for row in store.list_draft_rows(account_id)? {
        if let Some(ids) = row.payload.label_ids.filter(|ids| !ids.is_empty()) {
            local_label_ids.insert(row.draft_id, ids);
        }
    }
    let mut rows = Vec::with_capacity(stubs.len());
    for stub in &stubs {
        let d = client.get_draft(&stub.id)?;
        let m = map_message(&d.message);
        let body_text = m.body_text.clone().unwrap_or_default();
        let html = match (&m.body_html, &m.body_text) {
            (Some(html), _) => html.clone(),
            (None, Some(text)) if !text.is_empty() => format!("<p>{text}</p>"),
            _ => String::new(),
        };
        let payload = ComposePayload {
            from: String::new(), // filled by the composer's account context on resume
            to: split_addresses(&m.to),
            cc: split_addresses(&m.cc),
            // Gmail strips the Bcc header from stored drafts, so a resumed draft
            // has no recoverable Bcc recipients.
            bcc: Vec::new(),
            subject: m.subject.clone(),
            text: body_text,
            html,
            attachments: Vec::new(),
            thread_id: Some(d.message.thread_id.clone()),
            in_reply_to: None,
            references: None,
            draft_id: Some(d.id.clone()),
            label_ids: local_label_ids.get(&d.id).cloned(),
        };
        rows.push(DraftRow { draft_id: d.id.clone(), payload, updated_at: m.date });
    }
    store.replace_draft_rows(account_id, &rows, snapshot_at)?;
    notify();
    Ok(())
}

/// Discards the draft remotely (Gmail's drafts.delete is permanent: a discarded
/// draft does not land in Trash) and locally. A remote failure — typically the
/// draft is already gone — is logged and the local row is removed anyway,
/// otherwise a draft that reappears on every refresh would be left behind.
pub fn discard_draft(store: &Store, account_id: i64, draft_id: &str, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    if let Err(e) = client.delete_draft(draft_id) {
        log::warn!("[drafts] remote delete failed (already gone?): {e}");
    }
    store.delete_draft_row(account_id, draft_id)?;
    notify();
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gn_google::GoogleResult;
    use gn_google::error::GoogleError;
    use gn_google::gmail::api_types::{GmailApiDraft, GmailApiMessage, GmailDraftMessage, GmailDraftStub, GmailHeader, GmailPart, GmailPartBody};
    use parking_lot::Mutex;

    use super::*;
    use crate::testutil::{account, store, strings};
    use gn_google::b64::encode_base64url;

    fn payload() -> ComposePayload {
        ComposePayload {
            from: "me@x.com".into(),
            to: strings(&["bob@y.com"]),
            subject: "Draft hi".into(),
            text: "hello".into(),
            html: "<p>hello</p>".into(),
            ..Default::default()
        }
    }

    #[derive(Default)]
    struct DraftApi {
        calls: Mutex<Vec<String>>,
        deleted: Mutex<Vec<String>>,
        fail_delete: bool,
        remote: Option<GmailApiDraft>,
    }

    impl GmailApi for DraftApi {
        fn create_draft(&self, _raw: &str, _t: Option<&str>) -> GoogleResult<String> {
            self.calls.lock().push("create".into());
            Ok("d1".into())
        }
        fn update_draft(&self, id: &str, _raw: &str, _t: Option<&str>) -> GoogleResult<String> {
            self.calls.lock().push(format!("update:{id}"));
            Ok(id.into())
        }
        fn list_drafts(&self) -> GoogleResult<Vec<GmailDraftStub>> {
            Ok(self
                .remote
                .iter()
                .map(|d| GmailDraftStub {
                    id: d.id.clone(),
                    message: GmailDraftMessage { id: d.message.id.clone(), thread_id: d.message.thread_id.clone() },
                })
                .collect())
        }
        fn get_draft(&self, _id: &str) -> GoogleResult<GmailApiDraft> {
            Ok(self.remote.clone().expect("remote draft"))
        }
        fn delete_draft(&self, id: &str) -> GoogleResult<()> {
            self.deleted.lock().push(id.into());
            if self.fail_delete { Err(GoogleError::http(404, "404")) } else { Ok(()) }
        }
    }

    fn remote_draft(headers: &[(&str, &str)], body: &str) -> GmailApiDraft {
        GmailApiDraft {
            id: "d9".into(),
            message: GmailApiMessage {
                id: "m9".into(),
                thread_id: "t9".into(),
                internal_date: Some("1234".into()),
                payload: Some(GmailPart {
                    mime_type: "text/plain".into(),
                    headers: Some(headers.iter().map(|(n, v)| GmailHeader { name: (*n).into(), value: (*v).into() }).collect()),
                    body: Some(GmailPartBody { data: Some(encode_base64url(body.as_bytes())), ..Default::default() }),
                    ..Default::default()
                }),
                ..Default::default()
            },
        }
    }

    fn phone_draft() -> GmailApiDraft {
        remote_draft(&[("To", "ann@y.com"), ("Subject", "Phone draft")], "typed on my phone")
    }

    fn draft_row(id: &str, updated_at: i64, p: ComposePayload) -> DraftRow {
        DraftRow { draft_id: id.into(), payload: p, updated_at }
    }

    #[test]
    fn save_creates_then_updates_storing_the_mapping_locally() {
        let s = store();
        let a = account(&s, "me@x.com");
        let api = DraftApi::default();
        let id1 = save_draft(&s, a, None, &payload(), &api, &|| {}).unwrap();
        let id2 = save_draft(&s, a, Some(&id1), &payload(), &api, &|| {}).unwrap();
        assert_eq!([id1.as_str(), id2.as_str()], ["d1", "d1"]);
        assert_eq!(*api.calls.lock(), ["create", "update:d1"]);
        let rows = s.list_draft_rows(a).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].payload.draft_id.as_deref(), Some("d1"));
    }

    #[test]
    fn refresh_replaces_local_rows_from_the_remote_list() {
        let s = store();
        let a = account(&s, "me@x.com");
        let api = DraftApi { remote: Some(phone_draft()), ..Default::default() };
        refresh_drafts(&s, a, &api, &|| {}).unwrap();
        let rows = s.list_draft_rows(a).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].draft_id, "d9");
        assert_eq!(rows[0].payload.subject, "Phone draft");
        assert_eq!(rows[0].payload.to, ["ann@y.com"]);
        assert_eq!(rows[0].payload.text, "typed on my phone");
        assert_eq!(rows[0].payload.thread_id.as_deref(), Some("t9"));
    }

    #[test]
    fn refresh_preserves_a_locally_autosaved_draft_newer_than_the_remote_snapshot() {
        let s = store();
        let a = account(&s, "me@x.com");
        let future = gn_store::now_ms() + 24 * 60 * 60 * 1000;
        s.upsert_draft_row(a, &draft_row("local-only", future, ComposePayload { draft_id: Some("local-only".into()), ..payload() })).unwrap();
        let api = DraftApi { remote: Some(phone_draft()), ..Default::default() };
        refresh_drafts(&s, a, &api, &|| {}).unwrap();
        let rows = s.list_draft_rows(a).unwrap();
        let mut ids: Vec<&str> = rows.iter().map(|r| r.draft_id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["d9", "local-only"]);
        assert_eq!(rows.iter().find(|r| r.draft_id == "local-only").unwrap().updated_at, future);
    }

    #[test]
    fn refresh_preserves_label_ids_chosen_in_the_composer() {
        let s = store();
        let a = account(&s, "me@x.com");
        let labelled = ComposePayload {
            draft_id: Some("d9".into()),
            label_ids: Some(strings(&["Label_1", "Label_2", "Label_3"])),
            ..payload()
        };
        s.upsert_draft_row(a, &draft_row("d9", gn_store::now_ms() - 60_000, labelled)).unwrap();
        let api = DraftApi { remote: Some(phone_draft()), ..Default::default() };
        refresh_drafts(&s, a, &api, &|| {}).unwrap();
        let rows = s.list_draft_rows(a).unwrap();
        assert_eq!(rows[0].payload.label_ids.as_deref(), Some(strings(&["Label_1", "Label_2", "Label_3"]).as_slice()));
        // The rest of the payload still comes from the freshly-fetched remote draft.
        assert_eq!(rows[0].payload.subject, "Phone draft");
    }

    #[test]
    fn refresh_leaves_label_ids_unset_for_a_draft_that_never_had_any() {
        let s = store();
        let a = account(&s, "me@x.com");
        let api = DraftApi { remote: Some(remote_draft(&[("Subject", "S")], "")), ..Default::default() };
        refresh_drafts(&s, a, &api, &|| {}).unwrap();
        assert_eq!(s.list_draft_rows(a).unwrap()[0].payload.label_ids, None);
    }

    #[test]
    fn discard_deletes_remotely_and_locally_and_reports_the_change() {
        let s = store();
        let a = account(&s, "me@x.com");
        s.upsert_draft_row(a, &draft_row("d1", 1, payload())).unwrap();
        let api = DraftApi::default();
        let notified = Cell::new(0);
        discard_draft(&s, a, "d1", &api, &|| notified.set(notified.get() + 1)).unwrap();
        assert_eq!(*api.deleted.lock(), ["d1"]);
        assert!(s.list_draft_rows(a).unwrap().is_empty());
        assert_eq!(notified.get(), 1);
    }

    #[test]
    fn a_draft_already_gone_from_gmail_is_still_removed_locally() {
        let s = store();
        let a = account(&s, "me@x.com");
        s.upsert_draft_row(a, &draft_row("d1", 1, payload())).unwrap();
        let api = DraftApi { fail_delete: true, ..Default::default() };
        discard_draft(&s, a, "d1", &api, &|| {}).unwrap();
        assert!(s.list_draft_rows(a).unwrap().is_empty());
    }

    #[test]
    fn discarding_one_draft_leaves_the_others_alone() {
        let s = store();
        let a = account(&s, "me@x.com");
        let other = account(&s, "other@x.com");
        s.upsert_draft_row(a, &draft_row("d1", 1, payload())).unwrap();
        s.upsert_draft_row(a, &draft_row("d2", 2, payload())).unwrap();
        s.upsert_draft_row(other, &draft_row("d1", 3, payload())).unwrap();
        discard_draft(&s, a, "d1", &DraftApi::default(), &|| {}).unwrap();
        let ids: Vec<String> = s.list_draft_rows(a).unwrap().into_iter().map(|r| r.draft_id).collect();
        assert_eq!(ids, ["d2"]);
        // Same draft id under another account must survive — the delete is scoped.
        let other_ids: Vec<String> = s.list_draft_rows(other).unwrap().into_iter().map(|r| r.draft_id).collect();
        assert_eq!(other_ids, ["d1"]);
    }
}
