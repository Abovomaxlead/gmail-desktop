//! Bulk multi-thread action runner (archive / trash / mark-read) for
//! multi-select in the UI. Applies the corresponding single-thread server-first
//! action from `actions` to each thread id sequentially, collecting per-thread
//! successes and failures rather than aborting the batch, and notifies once at
//! the end instead of per thread.

use gn_core::types::{BulkAction, BulkFailure, BulkModifyResult};
use gn_store::Store;

use crate::actions::{archive_thread, set_thread_read_action, trash_thread_action};
use crate::{GmailApi, Notify};

/// Bulk actions reuse the single-thread server-first operations verbatim, one id
/// at a time. Each per-thread op only touches the local store after Google
/// accepts it, so a mid-batch failure never leaves the store ahead of reality;
/// we simply record the failure and continue with the remaining ids.
pub fn bulk_modify(
    store: &Store,
    account_id: i64,
    thread_ids: &[String],
    action: BulkAction,
    client: &dyn GmailApi,
    notify: Notify<'_>,
) -> BulkModifyResult {
    let mut result = BulkModifyResult::default();
    let silent = || {}; // notify once at the end, not per thread
    for thread_id in thread_ids {
        let outcome = match action {
            BulkAction::Archive => archive_thread(store, account_id, thread_id, client, &silent),
            BulkAction::Trash => trash_thread_action(store, account_id, thread_id, client, &silent),
            BulkAction::MarkRead => set_thread_read_action(store, account_id, thread_id, true, client, &silent),
        };
        match outcome {
            Ok(()) => result.ok.push(thread_id.clone()),
            Err(e) => result.failed.push(BulkFailure { thread_id: thread_id.clone(), error: e.to_string() }),
        }
    }
    if !result.ok.is_empty() {
        notify();
    }
    result
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gn_core::settings::InboxType;
    use gn_google::error::GoogleError;

    use super::*;
    use crate::testutil::{ActorFake, account, store, strings, thread};

    fn setup(ids: &[&str]) -> (Store, i64) {
        let s = store();
        let a = account(&s, "a@example.com");
        for id in ids {
            s.upsert_thread(a, &thread(id, 1, true, &["INBOX", "UNREAD"])).unwrap();
        }
        (s, a)
    }

    #[test]
    fn archive_calls_the_server_per_id_then_removes_inbox_locally() {
        let (s, a) = setup(&["t1", "t2", "t3"]);
        let actor = ActorFake::default();
        let r = bulk_modify(&s, a, &strings(&["t1", "t2", "t3"]), BulkAction::Archive, &actor, &|| {});
        assert_eq!(actor.calls(), ["modify t1 + -INBOX", "modify t2 + -INBOX", "modify t3 + -INBOX"]);
        assert_eq!(r.ok, ["t1", "t2", "t3"]);
        assert!(r.failed.is_empty());
        assert!(s.list_threads(a, 50, 0, InboxType::Default).unwrap().is_empty());
    }

    #[test]
    fn trash_calls_the_server_per_id_then_deletes_rows() {
        let (s, a) = setup(&["t1", "t2"]);
        let actor = ActorFake::default();
        let r = bulk_modify(&s, a, &strings(&["t1", "t2"]), BulkAction::Trash, &actor, &|| {});
        assert_eq!(actor.calls(), ["trash t1", "trash t2"]);
        assert_eq!(r.ok, ["t1", "t2"]);
        assert!(s.get_thread(a, "t1").unwrap().is_none());
        assert!(s.get_thread(a, "t2").unwrap().is_none());
    }

    #[test]
    fn mark_read_removes_unread_per_id_then_clears_it_locally() {
        let (s, a) = setup(&["t1", "t2"]);
        let actor = ActorFake::default();
        let r = bulk_modify(&s, a, &strings(&["t1", "t2"]), BulkAction::MarkRead, &actor, &|| {});
        assert_eq!(actor.calls(), ["modify t1 + -UNREAD", "modify t2 + -UNREAD"]);
        assert_eq!(r.ok, ["t1", "t2"]);
        assert!(!s.get_thread(a, "t1").unwrap().unwrap().unread);
        assert!(!s.get_thread(a, "t2").unwrap().unwrap().unread);
    }

    #[test]
    fn aggregates_partial_failures_and_continues_past_them() {
        let (s, a) = setup(&["t1", "t2", "t3"]);
        let actor = ActorFake::default();
        actor.fail_ids.lock().push("t2".into());
        let r = bulk_modify(&s, a, &strings(&["t1", "t2", "t3"]), BulkAction::Archive, &actor, &|| {});
        assert_eq!(r.ok, ["t1", "t3"]);
        assert_eq!(r.failed, [BulkFailure { thread_id: "t2".into(), error: "boom".into() }]);
        // server-first: the failed id keeps INBOX, the successful ones lost it
        assert!(s.get_thread(a, "t2").unwrap().unwrap().label_ids.contains(&"INBOX".to_owned()));
        assert!(!s.get_thread(a, "t1").unwrap().unwrap().label_ids.contains(&"INBOX".to_owned()));
        assert!(!s.get_thread(a, "t3").unwrap().unwrap().label_ids.contains(&"INBOX".to_owned()));
    }

    #[test]
    fn with_no_ids_it_is_a_no_op_that_never_notifies() {
        let (s, a) = setup(&["t1"]);
        let notified = Cell::new(0);
        let r = bulk_modify(&s, a, &[], BulkAction::Archive, &ActorFake::default(), &|| notified.set(notified.get() + 1));
        assert_eq!(r, BulkModifyResult::default());
        assert_eq!(notified.get(), 0);
        assert_eq!(s.list_threads(a, 50, 0, InboxType::Default).unwrap().len(), 1);
    }

    #[test]
    fn notifies_once_when_at_least_one_id_succeeds_never_when_all_fail() {
        let (s, a) = setup(&["t1", "t2"]);
        let notified = Cell::new(0);
        bulk_modify(&s, a, &strings(&["t1", "t2"]), BulkAction::Archive, &ActorFake::default(), &|| {
            notified.set(notified.get() + 1)
        });
        assert_eq!(notified.get(), 1);

        let (s2, a2) = setup(&["t1"]);
        let notified2 = Cell::new(0);
        let failing = ActorFake::failing(GoogleError::other("x"));
        let r = bulk_modify(&s2, a2, &strings(&["t1"]), BulkAction::Archive, &failing, &|| notified2.set(1));
        assert!(r.ok.is_empty());
        assert_eq!(r.failed.len(), 1);
        assert_eq!(notified2.get(), 0);
    }
}
