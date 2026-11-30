//! Resolves the reader's "folder chip" (the small label shown above an open
//! conversation, e.g. Inbox/Sent/a user label) from the current sidebar view,
//! falling back to the thread's own label membership for views without a single
//! current folder (search). Also decides whether the chip's remove (X)
//! affordance is meaningful for the resolved folder.

use crate::translate::I18nText;
use crate::types::{LabelRow, LabelType, ThreadRow};
use crate::view::View;

/// System (non-user) label ids the reader can encounter in the search fallback,
/// in the order we prefer to report them, with their translation keys.
const SYSTEM_LABEL_FALLBACK: [(&str, &str); 5] = [
    ("SENT", "folder.sent"),
    ("DRAFT", "folder.drafts"),
    ("SPAM", "folder.spam"),
    ("TRASH", "folder.trash"),
    ("STARRED", "folder.starred"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderChipKind {
    /// Removable: archives the thread.
    Inbox,
    /// Removable: removes just this user label.
    Label { label_id: String },
    /// Shown without a remove affordance.
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderChip {
    pub label: I18nText,
    pub kind: FolderChipKind,
}

impl FolderChip {
    fn new(label: I18nText, kind: FolderChipKind) -> Self {
        Self { label, kind }
    }
}

/// Resolves the reader's folder chip (label text + whether its ✕ is meaningful)
/// from the current sidebar view. INBOX is removable (archives the thread); a
/// user label view is removable (removes just that label); every other system
/// view (Sent, Spam, Trash, Drafts, Starred, Archive/All Mail, Snoozed) is
/// shown without a ✕.
///
/// Search has no single "current view" folder, so it falls back to the thread's
/// own label membership: Inbox first, then any user label present, then a known
/// system label, else "Archive". App-owned system names are i18n keys; user
/// label names pass through untranslated.
pub fn folder_chip_for(view: &View, thread: &ThreadRow, labels: &[LabelRow]) -> FolderChip {
    match view {
        View::Inbox => return FolderChip::new(I18nText::key("folder.inbox"), FolderChipKind::Inbox),
        View::Drafts => return FolderChip::new(I18nText::key("folder.drafts"), FolderChipKind::None),
        View::Snoozed => return FolderChip::new(I18nText::key("folder.snoozed"), FolderChipKind::None),
        View::Label { label_id, label_name } => {
            let is_user = labels.iter().any(|l| &l.id == label_id && l.kind == LabelType::User);
            let kind = if is_user { FolderChipKind::Label { label_id: label_id.clone() } } else { FolderChipKind::None };
            return FolderChip::new(I18nText::text(label_name), kind);
        }
        View::Search { .. } | View::Settings => {}
    }

    // search (or any view without a single folder): derive from the thread's own labels.
    let has = |id: &str| thread.label_ids.iter().any(|l| l == id);
    if has("INBOX") {
        return FolderChip::new(I18nText::key("folder.inbox"), FolderChipKind::Inbox);
    }
    if let Some(user) = labels.iter().find(|l| l.kind == LabelType::User && has(&l.id)) {
        return FolderChip::new(I18nText::text(&user.name), FolderChipKind::Label { label_id: user.id.clone() });
    }
    for (id, key) in SYSTEM_LABEL_FALLBACK {
        if has(id) {
            return FolderChip::new(I18nText::key(key), FolderChipKind::None);
        }
    }
    FolderChip::new(I18nText::key("folder.archive"), FolderChipKind::None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::test_en::t;
    use crate::types::{LabelListVisibility, MessageListVisibility};

    fn thread(label_ids: &[&str]) -> ThreadRow {
        ThreadRow {
            id: "t1".into(),
            snippet: String::new(),
            subject: "s".into(),
            participants: String::new(),
            last_message_at: 0,
            unread: false,
            label_ids: label_ids.iter().map(|s| s.to_string()).collect(),
        }
    }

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
        vec![label("Label_1", "Work", LabelType::User), label("STARRED", "Starred", LabelType::System)]
    }

    fn chip(view: View, t_labels: &[&str]) -> (String, FolderChipKind) {
        let c = folder_chip_for(&view, &thread(t_labels), &labels());
        (c.label.resolve(&t), c.kind)
    }

    fn lv(id: &str, name: &str) -> View {
        View::Label { label_id: id.into(), label_name: name.into() }
    }

    #[test]
    fn inbox_view_is_removable() {
        assert_eq!(chip(View::Inbox, &["INBOX"]), ("Inbox".into(), FolderChipKind::Inbox));
    }

    #[test]
    fn user_label_view_is_removable() {
        assert_eq!(chip(lv("Label_1", "Work"), &["Label_1"]), ("Work".into(), FolderChipKind::Label { label_id: "Label_1".into() }));
    }

    #[test]
    fn system_views_are_not_removable() {
        assert_eq!(chip(lv("STARRED", "Starred"), &["STARRED"]), ("Starred".into(), FolderChipKind::None));
        assert_eq!(chip(lv("SENT", "Sent"), &["SENT"]), ("Sent".into(), FolderChipKind::None));
        assert_eq!(chip(lv("SPAM", "Spam"), &["SPAM"]), ("Spam".into(), FolderChipKind::None));
        assert_eq!(chip(lv("TRASH", "Trash"), &["TRASH"]), ("Trash".into(), FolderChipKind::None));
        assert_eq!(chip(lv("ALL", "All Mail"), &["INBOX"]), ("All Mail".into(), FolderChipKind::None));
        assert_eq!(chip(View::Drafts, &["DRAFT"]), ("Drafts".into(), FolderChipKind::None));
        assert_eq!(chip(View::Snoozed, &["INBOX"]), ("Snoozed".into(), FolderChipKind::None));
    }

    fn search() -> View {
        View::Search { query: "q".into() }
    }

    #[test]
    fn search_falls_back_to_the_threads_own_membership() {
        assert_eq!(chip(search(), &["INBOX", "Label_1"]), ("Inbox".into(), FolderChipKind::Inbox));
        assert_eq!(chip(search(), &["Label_1"]), ("Work".into(), FolderChipKind::Label { label_id: "Label_1".into() }));
        assert_eq!(chip(search(), &["SENT"]), ("Sent".into(), FolderChipKind::None));
        assert_eq!(chip(search(), &[]), ("Archive".into(), FolderChipKind::None));
    }
}
