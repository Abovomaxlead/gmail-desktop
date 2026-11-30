//! Server-first single-thread mutation actions (archive, trash, label add/remove,
//! star, spam, mute, important, move, read/unread). Each action calls the Gmail
//! API first and only mirrors the change into the local SQLite store after
//! Google accepts it, so a failed API call never leaves local state ahead of
//! the server.

use gn_google::gmail::mapping::map_thread;
use gn_store::Store;

use crate::{GmailApi, Notify, Result};

fn owned(labels: &[&str]) -> Vec<String> {
    labels.iter().map(|l| (*l).to_owned()).collect()
}

pub fn archive_thread(store: &Store, account_id: i64, thread_id: &str, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    let remove = owned(&["INBOX"]);
    client.modify_thread(thread_id, &[], &remove)?;
    store.set_thread_labels(account_id, thread_id, &[], &remove)?;
    notify();
    Ok(())
}

pub fn trash_thread_action(store: &Store, account_id: i64, thread_id: &str, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    client.trash_thread(thread_id)?;
    store.delete_thread_rows(account_id, thread_id)?;
    notify();
    Ok(())
}

/// Undo of [`trash_thread_action`]. Untrash server-first, then re-insert the
/// thread from Gmail: the local rows were deleted on trash, so there is nothing
/// to patch and a label write would silently do nothing.
pub fn untrash_thread_action(store: &Store, account_id: i64, thread_id: &str, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    client.untrash_thread(thread_id)?;
    let (thread, messages) = map_thread(&client.get_thread_full(thread_id)?);
    store.upsert_thread(account_id, &thread)?;
    store.upsert_messages(account_id, &messages)?;
    notify();
    Ok(())
}

pub fn set_thread_labels_action(
    store: &Store,
    account_id: i64,
    thread_id: &str,
    add: &[String],
    remove: &[String],
    client: &dyn GmailApi,
    notify: Notify<'_>,
) -> Result<()> {
    client.modify_thread(thread_id, add, remove)?;
    store.set_thread_labels(account_id, thread_id, add, remove)?;
    notify();
    Ok(())
}

pub fn set_thread_starred(store: &Store, account_id: i64, thread_id: &str, starred: bool, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    let (add, remove) = if starred { (owned(&["STARRED"]), vec![]) } else { (vec![], owned(&["STARRED"])) };
    set_thread_labels_action(store, account_id, thread_id, &add, &remove, client, notify)
}

// Spam and mute also remove INBOX — that is Gmail's own semantic (reporting spam
// and muting both archive the conversation), not app policy.

pub fn report_spam_thread(store: &Store, account_id: i64, thread_id: &str, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    set_thread_labels_action(store, account_id, thread_id, &owned(&["SPAM"]), &owned(&["INBOX"]), client, notify)
}

/// MUTE is a real but hidden Gmail label id: it never appears in labels.list,
/// yet threads.modify accepts it, and Gmail then keeps future replies of the
/// muted thread out of the inbox server-side. The id lingering in our local
/// label ids is harmless — no view filters on it.
pub fn mute_thread_action(store: &Store, account_id: i64, thread_id: &str, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    set_thread_labels_action(store, account_id, thread_id, &owned(&["MUTE"]), &owned(&["INBOX"]), client, notify)
}

pub fn set_thread_important(store: &Store, account_id: i64, thread_id: &str, important: bool, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    let (add, remove) = if important { (owned(&["IMPORTANT"]), vec![]) } else { (vec![], owned(&["IMPORTANT"])) };
    set_thread_labels_action(store, account_id, thread_id, &add, &remove, client, notify)
}

/// A move to Trash is Gmail's trash endpoint, not a label write.
pub fn move_thread(
    store: &Store,
    account_id: i64,
    thread_id: &str,
    target_label_id: &str,
    remove_label_id: Option<&str>,
    client: &dyn GmailApi,
    notify: Notify<'_>,
) -> Result<()> {
    if target_label_id == "TRASH" {
        return trash_thread_action(store, account_id, thread_id, client, notify);
    }
    let remove = move_remove_labels(target_label_id, remove_label_id);
    set_thread_labels_action(store, account_id, thread_id, &[target_label_id.to_owned()], &remove, client, notify)
}

/// The label a move removes: the view's label, unless it is the target itself.
pub fn move_remove_labels(target_label_id: &str, remove_label_id: Option<&str>) -> Vec<String> {
    match remove_label_id {
        Some(r) if !r.is_empty() && r != target_label_id => vec![r.to_owned()],
        _ => Vec::new(),
    }
}

pub fn set_thread_read_action(store: &Store, account_id: i64, thread_id: &str, read: bool, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    let (add, remove) = if read { (vec![], owned(&["UNREAD"])) } else { (owned(&["UNREAD"]), vec![]) };
    client.modify_thread(thread_id, &add, &remove)?;
    store.set_thread_labels(account_id, thread_id, &add, &remove)?;
    notify();
    Ok(())
}

#[cfg(test)]
mod tests {
    use gn_google::error::GoogleError;

    use super::*;
    use crate::testutil::{ActorFake, seeded, strings, thread_full};
    use gn_core::settings::InboxType;

    fn inbox_len(s: &Store, a: i64) -> usize {
        s.list_threads(a, 50, 0, InboxType::Default).unwrap().len()
    }

    #[test]
    fn archive_calls_the_api_then_removes_inbox_locally() {
        let (s, a) = seeded();
        let actor = ActorFake::default();
        archive_thread(&s, a, "t1", &actor, &|| {}).unwrap();
        assert_eq!(actor.calls(), ["modify t1 + -INBOX"]);
        assert_eq!(inbox_len(&s, a), 0);
        assert!(s.get_thread(a, "t1").unwrap().is_some()); // row kept, just no longer in inbox
    }

    #[test]
    fn trash_calls_the_api_then_deletes_local_rows() {
        let (s, a) = seeded();
        let actor = ActorFake::default();
        trash_thread_action(&s, a, "t1", &actor, &|| {}).unwrap();
        assert_eq!(actor.calls(), ["trash t1"]);
        assert!(s.get_thread(a, "t1").unwrap().is_none());
    }

    #[test]
    fn set_read_toggles_unread_both_remotely_and_locally() {
        let (s, a) = seeded();
        let actor = ActorFake::default();
        set_thread_read_action(&s, a, "t1", true, &actor, &|| {}).unwrap();
        assert_eq!(actor.calls(), ["modify t1 + -UNREAD"]);
        assert!(!s.get_thread(a, "t1").unwrap().unwrap().unread);
        set_thread_read_action(&s, a, "t1", false, &actor, &|| {}).unwrap();
        assert!(s.get_thread(a, "t1").unwrap().unwrap().unread);
    }

    #[test]
    fn a_failing_api_call_leaves_the_store_untouched() {
        let (s, a) = seeded();
        let actor = ActorFake::failing(GoogleError::other("boom"));
        let err = archive_thread(&s, a, "t1", &actor, &|| {}).unwrap_err();
        assert!(err.to_string().contains("boom"));
        assert_eq!(inbox_len(&s, a), 1);
    }

    #[test]
    fn set_labels_is_server_first_and_updates_the_store() {
        let (s, a) = seeded();
        let actor = ActorFake::default();
        set_thread_labels_action(&s, a, "t1", &strings(&["Label_1"]), &[], &actor, &|| {}).unwrap();
        assert_eq!(actor.calls(), ["modify t1 +Label_1 -"]);
        assert!(s.get_thread(a, "t1").unwrap().unwrap().label_ids.contains(&"Label_1".to_owned()));
    }

    #[test]
    fn set_labels_leaves_the_store_untouched_when_the_api_fails() {
        let (s, a) = seeded();
        let actor = ActorFake::failing(GoogleError::other("nope"));
        assert!(set_thread_labels_action(&s, a, "t1", &strings(&["Label_1"]), &[], &actor, &|| {}).is_err());
        assert!(!s.get_thread(a, "t1").unwrap().unwrap().label_ids.contains(&"Label_1".to_owned()));
    }

    #[test]
    fn starred_is_sugar_over_set_labels() {
        let (s, a) = seeded();
        let actor = ActorFake::default();
        set_thread_starred(&s, a, "t1", true, &actor, &|| {}).unwrap();
        assert!(s.get_thread(a, "t1").unwrap().unwrap().label_ids.contains(&"STARRED".to_owned()));
        set_thread_starred(&s, a, "t1", false, &actor, &|| {}).unwrap();
        assert_eq!(actor.calls(), ["modify t1 +STARRED -", "modify t1 + -STARRED"]);
        assert!(!s.get_thread(a, "t1").unwrap().unwrap().label_ids.contains(&"STARRED".to_owned()));
    }

    #[test]
    fn move_adds_the_target_label_and_removes_the_source_view_label() {
        let (s, a) = seeded();
        let actor = ActorFake::default();
        move_thread(&s, a, "t1", "Label_1", Some("INBOX"), &actor, &|| {}).unwrap();
        assert_eq!(actor.calls(), ["modify t1 +Label_1 -INBOX"]);
        let t = s.get_thread(a, "t1").unwrap().unwrap();
        assert!(t.label_ids.contains(&"Label_1".to_owned()));
        assert!(!t.label_ids.contains(&"INBOX".to_owned()));
    }

    #[test]
    fn move_never_removes_the_target_itself_and_to_trash_trashes() {
        assert_eq!(move_remove_labels("Label_1", Some("Label_1")), Vec::<String>::new());
        assert_eq!(move_remove_labels("Label_1", None), Vec::<String>::new());
        let (s, a) = seeded();
        let actor = ActorFake::default();
        move_thread(&s, a, "t1", "TRASH", Some("INBOX"), &actor, &|| {}).unwrap();
        assert_eq!(actor.calls(), ["trash t1"]);
        assert!(s.get_thread(a, "t1").unwrap().is_none());
    }

    #[test]
    fn report_spam_adds_spam_and_removes_inbox_server_first() {
        let (s, a) = seeded();
        let actor = ActorFake::default();
        report_spam_thread(&s, a, "t1", &actor, &|| {}).unwrap();
        assert_eq!(actor.calls(), ["modify t1 +SPAM -INBOX"]);
        let row = s.get_thread(a, "t1").unwrap().unwrap();
        assert!(row.label_ids.contains(&"SPAM".to_owned()));
        assert!(!row.label_ids.contains(&"INBOX".to_owned()));
        assert_eq!(inbox_len(&s, a), 0);
    }

    #[test]
    fn mute_adds_the_hidden_mute_label_and_archives() {
        let (s, a) = seeded();
        let actor = ActorFake::default();
        mute_thread_action(&s, a, "t1", &actor, &|| {}).unwrap();
        assert_eq!(actor.calls(), ["modify t1 +MUTE -INBOX"]);
        let row = s.get_thread(a, "t1").unwrap().unwrap();
        assert!(row.label_ids.contains(&"MUTE".to_owned()));
        assert!(!row.label_ids.contains(&"INBOX".to_owned()));
    }

    #[test]
    fn important_sets_an_absolute_state_both_ways() {
        let (s, a) = seeded();
        let actor = ActorFake::default();
        set_thread_important(&s, a, "t1", true, &actor, &|| {}).unwrap();
        assert!(s.get_thread(a, "t1").unwrap().unwrap().label_ids.contains(&"IMPORTANT".to_owned()));
        set_thread_important(&s, a, "t1", false, &actor, &|| {}).unwrap();
        assert_eq!(actor.calls(), ["modify t1 +IMPORTANT -", "modify t1 + -IMPORTANT"]);
        assert!(!s.get_thread(a, "t1").unwrap().unwrap().label_ids.contains(&"IMPORTANT".to_owned()));
    }

    #[test]
    fn a_failing_api_call_leaves_spam_mute_important_untouched_locally() {
        let (s, a) = seeded();
        let actor = ActorFake::failing(GoogleError::other("boom"));
        assert!(report_spam_thread(&s, a, "t1", &actor, &|| {}).is_err());
        assert!(mute_thread_action(&s, a, "t1", &actor, &|| {}).is_err());
        assert!(set_thread_important(&s, a, "t1", true, &actor, &|| {}).is_err());
        assert_eq!(s.get_thread(a, "t1").unwrap().unwrap().label_ids, ["INBOX", "UNREAD"]);
    }

    #[test]
    fn untrash_untrashes_server_first_then_rereads_the_thread_into_the_store() {
        let (s, a) = seeded();
        let actor = ActorFake::default();
        *actor.full.lock() = Some(thread_full());
        // Trashing deletes the local rows, so undo cannot be a label patch.
        trash_thread_action(&s, a, "t1", &actor, &|| {}).unwrap();
        assert!(s.get_thread(a, "t1").unwrap().is_none());
        untrash_thread_action(&s, a, "t1", &actor, &|| {}).unwrap();
        assert_eq!(actor.calls(), ["trash t1", "untrash t1", "get t1"]);
        assert!(s.get_thread(a, "t1").unwrap().is_some());
    }
}
