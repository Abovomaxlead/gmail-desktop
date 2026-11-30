//! Thread snooze feature: snoozing removes INBOX (server-first) and records a
//! wake time locally; unsnoozing restores INBOX and clears the record.
//! [`wake_due_snoozes`] is polled by the sync loop to re-add INBOX+UNREAD and
//! fire a wake callback for any snooze whose time has passed, retrying on the
//! next pass if the API call fails.

use std::sync::Arc;

use gn_store::Store;

use crate::actions::set_thread_labels_action;
use crate::{GmailApi, Notify, Result};

pub fn snooze_thread_action(store: &Store, account_id: i64, thread_id: &str, wake_at: i64, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    set_thread_labels_action(store, account_id, thread_id, &[], &["INBOX".to_owned()], client, &|| {})?;
    store.add_snooze(account_id, thread_id, wake_at)?;
    notify();
    Ok(())
}

pub fn unsnooze_thread_action(store: &Store, account_id: i64, thread_id: &str, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    set_thread_labels_action(store, account_id, thread_id, &["INBOX".to_owned()], &[], client, &|| {})?;
    store.remove_snooze(account_id, thread_id)?;
    notify();
    Ok(())
}

/// Wakes every snooze due at `now`. A failing wake is logged and left in place
/// for the next pass. `on_wake(account, thread, subject)` fires per woken thread.
pub fn wake_due_snoozes(
    store: &Store,
    client_for: &dyn Fn(i64) -> Arc<dyn GmailApi>,
    notify: &dyn Fn(i64),
    on_wake: &dyn Fn(i64, &str, &str),
    now: i64,
) -> Result<()> {
    for due in store.due_snoozes(now)? {
        let woke = (|| -> Result<()> {
            set_thread_labels_action(
                store,
                due.account_id,
                &due.thread_id,
                &["INBOX".to_owned(), "UNREAD".to_owned()],
                &[],
                client_for(due.account_id).as_ref(),
                &|| notify(due.account_id),
            )?;
            store.remove_snooze(due.account_id, &due.thread_id)
        })();
        match woke {
            Ok(()) => {
                let subject = store.get_thread(due.account_id, &due.thread_id)?.map(|t| t.subject).unwrap_or_default();
                on_wake(due.account_id, &due.thread_id, &subject);
            }
            Err(e) => log::warn!("[snooze] wake failed for thread {}; will retry: {e}", due.thread_id),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use parking_lot::Mutex;

    use super::*;
    use crate::testutil::{ActorFake, account, offline, store, thread};
    use gn_store::DueSnooze;

    fn seed() -> (Store, i64) {
        let s = store();
        let a = account(&s, "a@x.com");
        let mut t = thread("t1", 1, false, &["INBOX"]);
        t.subject = "Wake me".into();
        s.upsert_thread(a, &t).unwrap();
        (s, a)
    }

    #[test]
    fn snooze_archives_server_first_and_lists_under_snoozed_until_due() {
        let (s, a) = seed();
        snooze_thread_action(&s, a, "t1", 5000, &ActorFake::default(), &|| {}).unwrap();
        assert!(!s.get_thread(a, "t1").unwrap().unwrap().label_ids.contains(&"INBOX".to_owned()));
        assert_eq!(s.list_snoozed_threads(a).unwrap().iter().map(|t| t.thread.id.as_str()).collect::<Vec<_>>(), ["t1"]);
        assert!(s.due_snoozes(1000).unwrap().is_empty());
        assert_eq!(s.due_snoozes(6000).unwrap(), [DueSnooze { account_id: a, thread_id: "t1".into() }]);
    }

    #[test]
    fn wake_restores_inbox_and_unread_clears_the_row_and_reports_the_wake() {
        let (s, a) = seed();
        snooze_thread_action(&s, a, "t1", 5000, &ActorFake::default(), &|| {}).unwrap();
        let woke = Mutex::new(Vec::<String>::new());
        wake_due_snoozes(
            &s,
            &|_| Arc::new(ActorFake::default()),
            &|_| {},
            &|_, thread, subject| woke.lock().push(format!("{thread}:{subject}")),
            6000,
        )
        .unwrap();
        let t = s.get_thread(a, "t1").unwrap().unwrap();
        assert!(t.label_ids.contains(&"INBOX".to_owned()));
        assert!(t.unread);
        assert!(s.list_snoozed_threads(a).unwrap().is_empty());
        assert_eq!(*woke.lock(), ["t1:Wake me"]);
    }

    #[test]
    fn a_failing_wake_keeps_the_snooze_row_for_the_next_tick() {
        let (s, a) = seed();
        snooze_thread_action(&s, a, "t1", 5000, &ActorFake::default(), &|| {}).unwrap();
        wake_due_snoozes(&s, &|_| Arc::new(ActorFake::failing(offline())), &|_| {}, &|_, _, _| {}, 6000).unwrap();
        assert_eq!(s.list_snoozed_threads(a).unwrap().len(), 1);
    }

    #[test]
    fn unsnooze_restores_inbox_immediately() {
        let (s, a) = seed();
        snooze_thread_action(&s, a, "t1", 5000, &ActorFake::default(), &|| {}).unwrap();
        unsnooze_thread_action(&s, a, "t1", &ActorFake::default(), &|| {}).unwrap();
        assert!(s.get_thread(a, "t1").unwrap().unwrap().label_ids.contains(&"INBOX".to_owned()));
        assert!(s.list_snoozed_threads(a).unwrap().is_empty());
    }
}
