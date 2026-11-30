//! Decides how a refresh should treat the current sidebar view against Gmail: a
//! real remote refresh for Inbox and fetchable label ids (user labels,
//! SPAM/TRASH), otherwise a local-only reload for views with no matching remote
//! endpoint (synthetic views, search, drafts, snoozed, settings).

use crate::types::{LabelRow, LabelType};
use crate::view::View;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshKind {
    Inbox,
    Label,
    Local,
}

/// Mirrors the gate the view selection applies: only INBOX and real Gmail label
/// ids (user labels, plus the SPAM/TRASH system labels) have a matching remote
/// refresh endpoint. Every other view — synthetic system views (ARCHIVE/ALL),
/// other system labels not backed by a fetchable id (STARRED, SENT), search,
/// drafts, snoozed, settings — falls back to a local-only reload, so a bogus
/// label id is never sent to the Gmail API.
pub fn refresh_kind_for(view: &View, labels: &[LabelRow]) -> RefreshKind {
    match view {
        View::Inbox => RefreshKind::Inbox,
        View::Label { label_id, .. } => {
            let is_user_label = labels.iter().any(|l| &l.id == label_id && l.kind == LabelType::User);
            if label_id == "SPAM" || label_id == "TRASH" || is_user_label { RefreshKind::Label } else { RefreshKind::Local }
        }
        _ => RefreshKind::Local,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{LabelListVisibility, MessageListVisibility};

    fn label(id: &str, kind: LabelType) -> LabelRow {
        LabelRow {
            id: id.into(),
            name: id.into(),
            kind,
            color: None,
            count: 0,
            unread_count: 0,
            label_list_visibility: LabelListVisibility::Show,
            message_list_visibility: MessageListVisibility::Show,
        }
    }

    fn lv(id: &str, name: &str) -> View {
        View::Label { label_id: id.into(), label_name: name.into() }
    }

    #[test]
    fn table() {
        let labels = [label("Label_1", LabelType::User), label("STARRED", LabelType::System)];
        let cases = [
            ("inbox view", View::Inbox, RefreshKind::Inbox),
            ("user label view", lv("Label_1", "Work"), RefreshKind::Label),
            ("SPAM system label view", lv("SPAM", "Spam"), RefreshKind::Label),
            ("TRASH system label view", lv("TRASH", "Trash"), RefreshKind::Label),
            ("synthetic ARCHIVE view", lv("ARCHIVE", "Archive"), RefreshKind::Local),
            ("synthetic ALL view", lv("ALL", "All Mail"), RefreshKind::Local),
            ("STARRED system label view", lv("STARRED", "Starred"), RefreshKind::Local),
            ("SENT system label view", lv("SENT", "Sent"), RefreshKind::Local),
            ("search view", View::Search { query: "q".into() }, RefreshKind::Local),
            ("drafts view", View::Drafts, RefreshKind::Local),
            ("snoozed view", View::Snoozed, RefreshKind::Local),
            ("settings view", View::Settings, RefreshKind::Local),
        ];
        for (name, view, expected) in cases {
            assert_eq!(refresh_kind_for(&view, &labels), expected, "{name}");
        }
    }
}
