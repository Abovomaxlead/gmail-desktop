//! Undo for ordinary thread actions. Archive, spam, mute, move and label
//! changes are all label mutations, so undoing one is another label mutation:
//! given what the thread's labels were before the action and the delta the
//! action applied, `inverse_delta` produces the delta that puts it back.

use std::collections::HashSet;

/// A label mutation, in the add/remove shape Gmail's `threads.modify` takes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LabelDelta {
    pub add: Vec<String>,
    pub remove: Vec<String>,
}

/// The delta that returns a thread to `before`, having just applied `applied`.
///
/// Only labels the thread genuinely carried are re-added and only labels it
/// genuinely lacked are removed, so an undo can never invent state: archiving a
/// thread that was not in the inbox and then undoing it does not file it into
/// the inbox, and undoing "add SPAM" on a thread that was already spam does nothing.
pub fn inverse_delta(before: &[String], applied: &LabelDelta) -> LabelDelta {
    let had: HashSet<&str> = before.iter().map(String::as_str).collect();
    LabelDelta {
        // The action removed these; put back the ones that were really there.
        add: applied.remove.iter().filter(|id| had.contains(id.as_str())).cloned().collect(),
        // The action added these; take away the ones that were not there before.
        remove: applied.add.iter().filter(|id| !had.contains(id.as_str())).cloned().collect(),
    }
}

/// True when a delta would change nothing, so the UI can skip offering an undo
/// that does nothing when pressed.
pub fn is_empty_delta(d: &LabelDelta) -> bool {
    d.add.is_empty() && d.remove.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }
    fn d(add: &[&str], remove: &[&str]) -> LabelDelta {
        LabelDelta { add: v(add), remove: v(remove) }
    }

    #[test]
    fn re_adds_a_label_the_action_removed() {
        assert_eq!(inverse_delta(&v(&["INBOX", "UNREAD"]), &d(&[], &["INBOX"])), d(&["INBOX"], &[]));
    }

    #[test]
    fn removes_a_label_the_action_added() {
        assert_eq!(inverse_delta(&v(&["INBOX"]), &d(&["STARRED"], &[])), d(&[], &["STARRED"]));
    }

    #[test]
    fn inverts_both_directions_at_once() {
        assert_eq!(inverse_delta(&v(&["INBOX"]), &d(&["SPAM"], &["INBOX"])), d(&["INBOX"], &["SPAM"]));
    }

    #[test]
    fn does_not_file_a_thread_into_a_label_it_never_had() {
        assert_eq!(inverse_delta(&v(&["Label_7"]), &d(&[], &["INBOX"])), d(&[], &[]));
    }

    #[test]
    fn does_not_remove_a_label_the_thread_already_carried() {
        assert_eq!(inverse_delta(&v(&["INBOX", "STARRED"]), &d(&["STARRED"], &[])), d(&[], &[]));
    }

    #[test]
    fn handles_a_move() {
        assert_eq!(
            inverse_delta(&v(&["INBOX", "Label_old"]), &d(&["Label_new"], &["Label_old"])),
            d(&["Label_old"], &["Label_new"])
        );
    }

    #[test]
    fn empty_applied_delta_is_a_no_op() {
        assert_eq!(inverse_delta(&v(&["INBOX"]), &d(&[], &[])), d(&[], &[]));
    }

    #[test]
    fn keeps_multiple_labels_in_the_order_the_action_listed_them() {
        assert_eq!(inverse_delta(&v(&["A", "B"]), &d(&[], &["B", "A"])), d(&["B", "A"], &[]));
    }

    #[test]
    fn is_empty_delta_only_when_nothing_changes() {
        assert!(is_empty_delta(&d(&[], &[])));
        assert!(!is_empty_delta(&d(&["INBOX"], &[])));
        assert!(!is_empty_delta(&d(&[], &["SPAM"])));
    }
}
