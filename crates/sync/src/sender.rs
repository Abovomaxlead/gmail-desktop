//! Outbox sender: drains an account's queued outgoing messages one at a time
//! (`claim_next`), MIME-encodes and sends each via the Gmail API, marks it sent
//! or failed, and cleans up the originating draft (remotely and locally) once a
//! queued reply-to-draft is confirmed sent. Scheduling (the periodic timer and
//! the undo-window wake-ups) lives in the backend.

use gn_google::gmail::mime::{build_mime, to_raw_base64url};
use gn_store::Store;

use crate::{GmailApi, Notify, Result};

pub fn process_outbox(store: &Store, account_id: i64, client: &dyn GmailApi, notify: Notify<'_>, now: i64) -> Result<()> {
    while let Some(item) = store.claim_next(account_id, now)? {
        notify();
        let raw = to_raw_base64url(&build_mime(&item.payload));
        let sent_id = match client.send_message(&raw, item.payload.thread_id.as_deref()) {
            Ok(id) => Some(id),
            Err(e) => {
                store.mark_failed(item.id, &e.to_string(), now)?;
                None
            }
        };
        if let Some(sent_id) = sent_id {
            // A mark_sent failure must not re-queue: the message is already accepted
            // by Gmail, and a retry would send a duplicate.
            if let Err(e) = store.mark_sent(item.id) {
                log::error!("[sender] message {} was sent but could not be marked sent: {e}", item.id);
            }
            // Same reasoning for labelling: the message is out. A failed modify
            // costs the label, not the mail, so it must never abort the drain.
            if let Some(label_ids) = item.payload.label_ids.as_ref().filter(|l| !l.is_empty())
                && let Err(e) = client.modify_message(&sent_id, label_ids, &[])
            {
                log::warn!("[sender] could not label sent message {sent_id}: {e}");
            }
            if let Some(draft_id) = &item.payload.draft_id {
                let _ = client.delete_draft(draft_id);
                store.delete_draft_row(item.account_id, draft_id)?;
            }
        }
        notify();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gn_core::types::ComposePayload;
    use gn_google::GoogleResult;
    use gn_google::b64::decode_base64url_string;
    use gn_google::error::GoogleError;
    use parking_lot::Mutex;

    use super::*;
    use crate::testutil::{account, store, strings};

    fn payload() -> ComposePayload {
        ComposePayload {
            from: "me@example.com".into(),
            to: strings(&["a@x.com"]),
            subject: "hi".into(),
            text: "body".into(),
            html: "<p>body</p>".into(),
            thread_id: Some("thread-9".into()),
            ..Default::default()
        }
    }

    /// `(message id, labels added, labels removed)`.
    type ModifyCall = (String, Vec<String>, Vec<String>);

    #[derive(Default)]
    struct Sender {
        sent: Mutex<Vec<(String, Option<String>)>>,
        modify: Mutex<Vec<ModifyCall>>,
        deleted: Mutex<Vec<String>>,
        fail_send: Option<&'static str>,
        fail_modify: bool,
    }

    impl GmailApi for Sender {
        fn send_message(&self, raw: &str, thread_id: Option<&str>) -> GoogleResult<String> {
            if let Some(msg) = self.fail_send {
                return Err(GoogleError::other(msg));
            }
            let mut sent = self.sent.lock();
            sent.push((raw.to_owned(), thread_id.map(str::to_owned)));
            Ok(format!("m-{}", sent.len()))
        }
        fn delete_draft(&self, id: &str) -> GoogleResult<()> {
            self.deleted.lock().push(id.to_owned());
            Ok(())
        }
        fn modify_message(&self, id: &str, add: &[String], remove: &[String]) -> GoogleResult<()> {
            self.modify.lock().push((id.to_owned(), add.to_vec(), remove.to_vec()));
            if self.fail_modify { Err(GoogleError::http(403, "403")) } else { Ok(()) }
        }
    }

    fn setup() -> (gn_store::Store, i64) {
        let s = store();
        let a = account(&s, "a@example.com");
        (s, a)
    }

    #[test]
    fn sends_the_mime_raw_with_the_thread_id_and_marks_sent() {
        let (s, a) = setup();
        s.enqueue(a, &payload(), 0, 0).unwrap();
        let sender = Sender::default();
        let notified = Cell::new(0);
        process_outbox(&s, a, &sender, &|| notified.set(notified.get() + 1), 1000).unwrap();
        let sent = sender.sent.lock();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].1.as_deref(), Some("thread-9"));
        assert!(decode_base64url_string(&sent[0].0).contains("Subject: hi"));
        assert!(s.list_outbox(a).unwrap().is_empty()); // sent -> hidden
        assert!(notified.get() >= 2); // sending + sent transitions
    }

    #[test]
    fn a_send_failure_surfaces_as_a_pending_retry_with_the_error_recorded() {
        let (s, a) = setup();
        s.enqueue(a, &payload(), 0, 0).unwrap();
        let sender = Sender { fail_send: Some("quota exceeded"), ..Default::default() };
        process_outbox(&s, a, &sender, &|| {}, 1000).unwrap();
        let row = &s.list_outbox(a).unwrap()[0];
        assert_eq!(row.state, gn_core::types::OutboxState::Pending);
        assert!(row.last_error.as_deref().unwrap().contains("quota exceeded"));
        assert!(row.next_attempt_at > 1000);
    }

    #[test]
    fn drains_multiple_due_items_in_one_run() {
        let (s, a) = setup();
        s.enqueue(a, &payload(), 0, 0).unwrap();
        s.enqueue(a, &ComposePayload { subject: "second".into(), ..payload() }, 0, 0).unwrap();
        let sender = Sender::default();
        process_outbox(&s, a, &sender, &|| {}, 1000).unwrap();
        assert_eq!(sender.sent.lock().len(), 2);
        assert!(s.list_outbox(a).unwrap().is_empty());
    }

    #[test]
    fn a_sent_item_is_never_resent_by_a_subsequent_drain() {
        let (s, a) = setup();
        s.enqueue(a, &payload(), 0, 0).unwrap();
        let sender = Sender::default();
        process_outbox(&s, a, &sender, &|| {}, 1000).unwrap();
        process_outbox(&s, a, &sender, &|| {}, 10_000_000).unwrap();
        assert_eq!(sender.sent.lock().len(), 1);
    }

    #[test]
    fn an_item_still_inside_its_undo_window_is_left_alone() {
        let (s, a) = setup();
        s.enqueue(a, &payload(), 10_000, 0).unwrap(); // due at t = 10_000
        let sender = Sender::default();
        process_outbox(&s, a, &sender, &|| {}, 5_000).unwrap();
        assert!(sender.sent.lock().is_empty());
        process_outbox(&s, a, &sender, &|| {}, 10_000).unwrap();
        assert_eq!(sender.sent.lock().len(), 1);
    }

    #[test]
    fn applies_the_chosen_labels_to_the_sent_message() {
        let (s, a) = setup();
        s.enqueue(a, &ComposePayload { label_ids: Some(strings(&["Label_5", "Label_9"])), ..payload() }, 0, 0).unwrap();
        let sender = Sender::default();
        process_outbox(&s, a, &sender, &|| {}, 1000).unwrap();
        assert_eq!(*sender.modify.lock(), [("m-1".to_owned(), strings(&["Label_5", "Label_9"]), vec![])]);
    }

    #[test]
    fn does_not_call_modify_when_no_labels_were_chosen() {
        let (s, a) = setup();
        s.enqueue(a, &payload(), 0, 0).unwrap();
        let sender = Sender::default();
        process_outbox(&s, a, &sender, &|| {}, 1000).unwrap();
        assert!(sender.modify.lock().is_empty());
    }

    #[test]
    fn a_failing_modify_does_not_requeue_the_message() {
        let (s, a) = setup();
        s.enqueue(a, &ComposePayload { label_ids: Some(strings(&["Label_5"])), ..payload() }, 0, 0).unwrap();
        let sender = Sender { fail_modify: true, ..Default::default() };
        process_outbox(&s, a, &sender, &|| {}, 1000).unwrap();
        // The message is already accepted by Gmail; a retry would send a duplicate.
        assert_eq!(sender.sent.lock().len(), 1);
        assert!(s.list_outbox(a).unwrap().is_empty());
    }

    #[test]
    fn a_sent_reply_to_a_draft_cleans_the_draft_up_remotely_and_locally() {
        let (s, a) = setup();
        let p = ComposePayload { draft_id: Some("d7".into()), ..payload() };
        s.upsert_draft_row(a, &gn_core::types::DraftRow { draft_id: "d7".into(), payload: p.clone(), updated_at: 1 }).unwrap();
        s.enqueue(a, &p, 0, 0).unwrap();
        let sender = Sender::default();
        process_outbox(&s, a, &sender, &|| {}, 1000).unwrap();
        assert_eq!(*sender.deleted.lock(), ["d7"]);
        assert!(s.list_draft_rows(a).unwrap().is_empty());
    }
}
