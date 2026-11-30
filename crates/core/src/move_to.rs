//! Pure data layer for the "Move to" picker (`v` / Ctrl+Shift+V). Computes the
//! list of valid move targets for a thread (Inbox, applicable user labels,
//! Spam, Trash), supports filtering by typed query, and provides clamped
//! arrow-key navigation over the filtered list. Mirrors Gmail's Move-to; the UI
//! renders these and maps a picked target onto move-thread / report-spam.

use crate::translate::{I18nText, Translate};
use crate::types::{LabelRow, LabelType, ThreadRow};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveTargetKind {
    Inbox,
    Label,
    Spam,
    Trash,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveTarget {
    /// Gmail label id: `INBOX`, `SPAM`, `TRASH`, or a user label id.
    pub id: String,
    /// App-owned names are i18n keys; user-label names pass through untranslated.
    pub name: I18nText,
    pub kind: MoveTargetKind,
}

/// Inbox (only when the thread left it), user labels the thread doesn't already
/// carry, then Spam and Trash.
pub fn move_to_targets(thread: &ThreadRow, labels: &[LabelRow]) -> Vec<MoveTarget> {
    let has = |id: &str| thread.label_ids.iter().any(|l| l == id);
    let mut targets = Vec::new();
    if !has("INBOX") {
        targets.push(MoveTarget { id: "INBOX".into(), name: I18nText::key("folder.inbox"), kind: MoveTargetKind::Inbox });
    }
    for l in labels {
        if l.kind != LabelType::User || has(&l.id) {
            continue;
        }
        targets.push(MoveTarget { id: l.id.clone(), name: I18nText::text(&l.name), kind: MoveTargetKind::Label });
    }
    if !has("SPAM") {
        targets.push(MoveTarget { id: "SPAM".into(), name: I18nText::key("folder.spam"), kind: MoveTargetKind::Spam });
    }
    if !has("TRASH") {
        targets.push(MoveTarget { id: "TRASH".into(), name: I18nText::key("folder.trash"), kind: MoveTargetKind::Trash });
    }
    targets
}

/// Trimmed, case-insensitive substring match against the localised names; an
/// empty query passes everything through.
pub fn filter_targets(targets: &[MoveTarget], query: &str, t: Translate) -> Vec<MoveTarget> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return targets.to_vec();
    }
    targets.iter().filter(|tg| tg.name.resolve(t).to_lowercase().contains(&q)).cloned().collect()
}

/// Clamped (non-wrapping) arrow-key navigation over the filtered list.
pub fn step_active_index(count: usize, current: usize, delta: i32) -> usize {
    if count == 0 {
        return 0;
    }
    let next = (current as i64 + i64::from(delta)).clamp(0, count as i64 - 1);
    next as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::test_en::t;
    use crate::types::{LabelListVisibility, MessageListVisibility};

    fn label(id: &str, name: &str, kind: LabelType) -> LabelRow {
        LabelRow {
            id: id.into(),
            name: name.into(),
            kind,
            color: None,
            count: 0,
            unread_count: 0,
            label_list_visibility: LabelListVisibility::Show,
            message_list_visibility: MessageListVisibility::Show,
        }
    }

    fn labels() -> Vec<LabelRow> {
        vec![
            label("Label_1", "Receipts", LabelType::User),
            label("Label_2", "Travel", LabelType::User),
            label("STARRED", "Starred", LabelType::System),
        ]
    }

    fn thread(label_ids: &[&str]) -> ThreadRow {
        ThreadRow {
            id: "t1".into(),
            snippet: String::new(),
            subject: "s".into(),
            participants: String::new(),
            last_message_at: 1,
            unread: false,
            label_ids: label_ids.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn inbox_thread_is_offered_user_labels_spam_and_trash() {
        let targets = move_to_targets(&thread(&["INBOX"]), &labels());
        assert_eq!(targets.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["Label_1", "Label_2", "SPAM", "TRASH"]);
        assert_eq!(
            targets.iter().map(|t| t.kind).collect::<Vec<_>>(),
            [MoveTargetKind::Label, MoveTargetKind::Label, MoveTargetKind::Spam, MoveTargetKind::Trash]
        );
    }

    #[test]
    fn archived_thread_is_offered_the_inbox_first() {
        let targets = move_to_targets(&thread(&[]), &labels());
        assert_eq!(
            targets[0],
            MoveTarget { id: "INBOX".into(), name: I18nText::key("folder.inbox"), kind: MoveTargetKind::Inbox }
        );
        assert_eq!(targets[0].name.resolve(&t), "Inbox");
    }

    #[test]
    fn carried_labels_and_system_labels_are_never_offered() {
        let ids: Vec<String> = move_to_targets(&thread(&["INBOX", "Label_1"]), &labels()).into_iter().map(|t| t.id).collect();
        assert!(!ids.contains(&"Label_1".to_string()));
        assert!(!ids.contains(&"STARRED".to_string()));
        assert!(ids.contains(&"Label_2".to_string()));
    }

    #[test]
    fn spam_and_trash_have_localised_names_and_drop_off_when_applied() {
        let targets = move_to_targets(&thread(&["INBOX"]), &labels());
        let name = |k| targets.iter().find(|t| t.kind == k).unwrap().name.resolve(&t);
        assert_eq!(name(MoveTargetKind::Spam), "Spam");
        assert_eq!(name(MoveTargetKind::Trash), "Trash");
        let kinds: Vec<_> = move_to_targets(&thread(&["TRASH", "SPAM"]), &labels()).into_iter().map(|t| t.kind).collect();
        assert!(!kinds.contains(&MoveTargetKind::Trash));
        assert!(!kinds.contains(&MoveTargetKind::Spam));
    }

    #[test]
    fn filter_targets_is_trimmed_case_insensitive_substring_match() {
        let targets = move_to_targets(&thread(&["INBOX"]), &labels());
        assert_eq!(filter_targets(&targets, "", &t), targets);
        assert_eq!(filter_targets(&targets, "  rece ", &t), [targets[0].clone()]);
        assert_eq!(filter_targets(&targets, "TRAV", &t).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["Label_2"]);
        assert!(filter_targets(&targets, "zzz", &t).is_empty());
    }

    #[test]
    fn step_active_index_clamps_and_survives_empty_list() {
        assert_eq!(step_active_index(3, 0, 1), 1);
        assert_eq!(step_active_index(3, 2, 1), 2);
        assert_eq!(step_active_index(3, 0, -1), 0);
        assert_eq!(step_active_index(0, 0, 1), 0);
    }
}
