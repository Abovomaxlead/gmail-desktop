//! UI-side presentation logic that has no gpui types, so it is unit-tested: the grouped list rows, the
//! selection state, the sidebar's system-view table and label tree, page/bulk/date strings. The shared
//! pure helpers (`date_groups`, `selection`, `folder_chip`, `quoted_text`, ...) live in `gn_core` and
//! are used from here and from the views directly.

use std::collections::HashSet;

use gn_core::date_groups::{DateGroupLabel, GroupLabel, InboxSectionLabel, group_threads};
use gn_core::selection::{NextSelectionInput, SelectionMode, next_selection};
use gn_core::settings::InboxType;
use gn_core::view::View;
use gn_core::{BulkAction, LabelListVisibility, LabelRow, LabelType, ThreadRow, ViewCounts};

use crate::i18n::{t, t_args};

/// `#rrggbb` to 0xRRGGBB.
pub fn hex_u32(s: &str) -> Option<u32> {
    let s = s.trim().strip_prefix('#')?;
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(s, 16).ok()
}

// --- grouped list rows ------------------------------------------------------------------------------

/// One entry of the flattened (grouped) thread list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListRow {
    Header(GroupLabel),
    /// Index into the loaded thread page.
    Thread(usize),
}

/// i18n key of a group header (port of `GROUP_KEYS`).
pub fn group_key(label: GroupLabel) -> &'static str {
    match label {
        GroupLabel::Date(DateGroupLabel::Today) => "threadList.dateToday",
        GroupLabel::Date(DateGroupLabel::Yesterday) => "threadList.dateYesterday",
        GroupLabel::Date(DateGroupLabel::ThisWeek) => "threadList.dateThisWeek",
        GroupLabel::Date(DateGroupLabel::Earlier) => "threadList.dateEarlier",
        GroupLabel::Section(InboxSectionLabel::Unread) => "threadList.sectionUnread",
        GroupLabel::Section(InboxSectionLabel::Starred) => "threadList.sectionStarred",
        GroupLabel::Section(InboxSectionLabel::Important) => "threadList.sectionImportant",
        GroupLabel::Section(InboxSectionLabel::EverythingElse) => "threadList.sectionOther",
    }
}

/// Flattens the grouped page into header/thread rows (thread rows index into `threads`).
pub fn build_rows(threads: &[ThreadRow], inbox_type: InboxType, now: i64) -> Vec<ListRow> {
    let mut rows = Vec::with_capacity(threads.len() + 4);
    for group in group_threads(threads, inbox_type, now) {
        rows.push(ListRow::Header(group.label));
        for item in group.items {
            if let Some(i) = threads.iter().position(|t| std::ptr::eq(t, item)) {
                rows.push(ListRow::Thread(i));
            }
        }
    }
    rows
}

// --- selection --------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Selection {
    pub selected: HashSet<String>,
    pub anchor: Option<String>,
}

impl Selection {
    /// File-manager style multi-select: toggle one row, or range from the anchor in `ordered_ids`.
    pub fn apply(&self, ordered_ids: &[String], target: &str, mode: SelectionMode) -> Selection {
        let r = next_selection(NextSelectionInput {
            ordered_ids,
            selected: &self.selected,
            anchor_id: self.anchor.as_deref(),
            target_id: target,
            mode,
        });
        Selection { selected: r.selected, anchor: r.anchor_id }
    }
}

// --- sidebar ----------------------------------------------------------------------------------------

pub struct SystemView {
    pub key: &'static str,
    pub label_id: &'static str,
    pub title_key: &'static str,
    pub icon: &'static str,
}

/// Order follows Gmail's own sidebar: primary folders, All Mail before Spam/Trash, categories last.
pub const SYSTEM_VIEWS: [SystemView; 14] = [
    SystemView { key: "inbox", label_id: "INBOX", title_key: "folder.inbox", icon: crate::icon_data::FOLDER_INBOX },
    SystemView { key: "starred", label_id: "STARRED", title_key: "folder.starred", icon: crate::icon_data::FOLDER_STARRED },
    SystemView { key: "important", label_id: "IMPORTANT", title_key: "folder.important", icon: crate::icon_data::IMPORTANT },
    SystemView { key: "snoozed", label_id: "", title_key: "folder.snoozed", icon: crate::icon_data::FOLDER_SNOOZED },
    SystemView { key: "sent", label_id: "SENT", title_key: "folder.sent", icon: crate::icon_data::FOLDER_SENT },
    SystemView { key: "drafts", label_id: "", title_key: "folder.drafts", icon: crate::icon_data::FOLDER_DRAFTS },
    SystemView { key: "archive", label_id: "ARCHIVE", title_key: "folder.archive", icon: crate::icon_data::FOLDER_ARCHIVE },
    SystemView { key: "allmail", label_id: "ALL", title_key: "folder.allmail", icon: crate::icon_data::FOLDER_ALLMAIL },
    SystemView { key: "spam", label_id: "SPAM", title_key: "folder.spam", icon: crate::icon_data::FOLDER_SPAM },
    SystemView { key: "trash", label_id: "TRASH", title_key: "folder.trash", icon: crate::icon_data::FOLDER_TRASH },
    SystemView { key: "social", label_id: "CATEGORY_SOCIAL", title_key: "folder.social", icon: crate::icon_data::FOLDER_SOCIAL },
    SystemView { key: "updates", label_id: "CATEGORY_UPDATES", title_key: "folder.updates", icon: crate::icon_data::FOLDER_UPDATES },
    SystemView { key: "forums", label_id: "CATEGORY_FORUMS", title_key: "folder.forums", icon: crate::icon_data::FOLDER_FORUMS },
    SystemView { key: "promotions", label_id: "CATEGORY_PROMOTIONS", title_key: "folder.promotions", icon: crate::icon_data::FOLDER_PROMOTIONS },
];

/// The view a system folder row opens.
pub fn view_for(key: &str, label_id: &str, title: &str) -> View {
    match key {
        "inbox" => View::Inbox,
        "drafts" => View::Drafts,
        "snoozed" => View::Snoozed,
        _ => View::Label { label_id: label_id.to_string(), label_name: title.to_string() },
    }
}

/// Sidebar badge for a system folder (`inbox` is an unread count, the rest are totals).
pub fn folder_count(counts: &ViewCounts, key: &str) -> u32 {
    match key {
        "inbox" => counts.inbox,
        "starred" => counts.starred,
        "important" => counts.important,
        "snoozed" => counts.snoozed,
        "sent" => counts.sent,
        "drafts" => counts.drafts,
        "archive" => counts.archive,
        "spam" => counts.spam,
        "trash" => counts.trash,
        "allmail" => counts.allmail,
        "social" => counts.social,
        "updates" => counts.updates,
        "forums" => counts.forums,
        "promotions" => counts.promotions,
        _ => 0,
    }
}

/// Whether sidebar row `candidate` is the active view (labels compare by id).
pub fn is_active(view: &View, candidate: &View) -> bool {
    match (view, candidate) {
        (View::Label { label_id: a, .. }, View::Label { label_id: b, .. }) => a == b,
        (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

/// User labels shown in the sidebar: user type, not hidden, `labelShowIfUnread` only while unread.
pub fn sidebar_user_labels(labels: &[LabelRow]) -> Vec<&LabelRow> {
    let mut users: Vec<&LabelRow> = labels
        .iter()
        .filter(|l| l.kind == LabelType::User)
        .filter(|l| l.label_list_visibility != LabelListVisibility::Hide)
        .filter(|l| l.label_list_visibility != LabelListVisibility::ShowIfUnread || l.unread_count > 0)
        .collect();
    users.sort_by_key(|l| l.name.to_lowercase());
    users
}

/// Splits a `Parent/Child` label name into (nesting depth, short name).
pub fn label_depth_and_name(name: &str) -> (usize, &str) {
    let depth = name.matches('/').count();
    let short = name.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or(name);
    (depth, short)
}

// --- strings ----------------------------------------------------------------------------------------

/// `1–50 of 234`; an empty view reads `0 of 0`.
pub fn page_label(page: u32, total: u32, page_size: u32) -> String {
    if total == 0 {
        return t("list.pageEmpty");
    }
    let start = page * page_size + 1;
    let end = total.min((page + 1) * page_size);
    t_args("list.pageRange", &[("start", &start.to_string()), ("end", &end.to_string()), ("total", &total.to_string())])
}

/// Toast for a finished bulk action (all done, or `ok` of `total`).
pub fn bulk_toast(action: BulkAction, ok: usize, total: usize) -> String {
    if ok == total {
        return t(match action {
            BulkAction::Archive => "bulk.archived",
            BulkAction::Trash => "bulk.trashed",
            BulkAction::MarkRead => "bulk.markedRead",
        });
    }
    let key = match action {
        BulkAction::Archive => "bulk.partialArchived",
        BulkAction::Trash => "bulk.partialTrashed",
        BulkAction::MarkRead => "bulk.partialMarkedRead",
    };
    t_args(key, &[("ok", &ok.to_string()), ("total", &total.to_string())])
}

fn local(epoch_ms: i64) -> Option<chrono::DateTime<chrono::Local>> {
    use chrono::TimeZone as _;
    chrono::Local.timestamp_millis_opt(epoch_ms).single()
}

/// A short local date for list rows (`30 Nov 2026`, `30-11-2026` in Dutch).
pub fn short_date(epoch_ms: i64) -> String {
    let Some(d) = local(epoch_ms) else { return String::new() };
    match crate::i18n::language() {
        gn_core::settings::AppLanguage::En => d.format("%-d %b %Y").to_string(),
        gn_core::settings::AppLanguage::Nl => d.format("%d-%m-%Y").to_string(),
    }
}

/// A full local date and time for message headers.
pub fn long_date(epoch_ms: i64) -> String {
    let Some(d) = local(epoch_ms) else { return String::new() };
    match crate::i18n::language() {
        gn_core::settings::AppLanguage::En => d.format("%a, %-d %b %Y, %H:%M").to_string(),
        gn_core::settings::AppLanguage::Nl => d.format("%a %d-%m-%Y %H:%M").to_string(),
    }
}

/// First letter of a display name, upper-cased (avatar initial).
pub fn initial_of(s: &str) -> String {
    s.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use chrono::{Local, NaiveDate, TimeZone};
    use gn_core::date_groups::DateGroupLabel as D;
    use gn_core::settings::AppLanguage;

    use super::*;

    fn ms(y: i32, m: u32, d: u32, h: u32) -> i64 {
        let naive = NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, 0, 0).unwrap();
        Local.from_local_datetime(&naive).earliest().unwrap().timestamp_millis()
    }

    fn thread(id: &str, at: i64, unread: bool, labels: &[&str]) -> ThreadRow {
        ThreadRow {
            id: id.into(),
            snippet: String::new(),
            subject: String::new(),
            participants: String::new(),
            last_message_at: at,
            unread,
            label_ids: labels.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn label(id: &str, name: &str, kind: LabelType, vis: LabelListVisibility) -> LabelRow {
        LabelRow {
            id: id.into(),
            name: name.into(),
            kind,
            color: None,
            count: 0,
            unread_count: 0,
            label_list_visibility: vis,
            message_list_visibility: gn_core::MessageListVisibility::Show,
        }
    }

    #[test]
    fn rows_interleave_headers_and_thread_indices() {
        let now = ms(2026, 7, 13, 15);
        let ts = [thread("a", now, false, &[]), thread("b", ms(2026, 6, 1, 9), false, &[]), thread("c", now, false, &[])];
        let rows = build_rows(&ts, InboxType::Default, now);
        assert_eq!(
            rows,
            [
                ListRow::Header(GroupLabel::Date(D::Today)),
                ListRow::Thread(0),
                ListRow::Thread(2),
                ListRow::Header(GroupLabel::Date(D::Earlier)),
                ListRow::Thread(1),
            ]
        );
        assert!(build_rows(&[], InboxType::Default, now).is_empty());
    }

    #[test]
    fn priority_sections_get_their_own_header_keys() {
        let now = ms(2026, 7, 13, 15);
        let ts = [thread("a", now, true, &[]), thread("b", now, false, &[])];
        let rows = build_rows(&ts, InboxType::Unread, now);
        let keys: Vec<_> = rows.iter().filter_map(|r| if let ListRow::Header(h) = r { Some(group_key(*h)) } else { None }).collect();
        assert_eq!(keys, ["threadList.sectionUnread", "threadList.sectionOther"]);
    }

    #[test]
    fn selection_wraps_the_core_reducer() {
        let order: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        let s = Selection::default().apply(&order, "b", SelectionMode::Toggle);
        assert_eq!(s.anchor.as_deref(), Some("b"));
        let s = s.apply(&order, "d", SelectionMode::Range);
        let mut got: Vec<_> = s.selected.iter().cloned().collect();
        got.sort();
        assert_eq!(got, ["b", "c", "d"]);
        assert_eq!(s.anchor.as_deref(), Some("b"));
    }

    #[test]
    fn sidebar_labels_respect_visibility_and_sort() {
        use LabelListVisibility as V;
        let all = [
            label("b", "b/Child", LabelType::User, V::Show),
            label("a", "A", LabelType::User, V::Show),
            label("h", "Hidden", LabelType::User, V::Hide),
            label("u", "Unread only", LabelType::User, V::ShowIfUnread),
            label("INBOX", "Inbox", LabelType::System, V::Show),
        ];
        let ids: Vec<_> = sidebar_user_labels(&all).iter().map(|l| l.id.clone()).collect();
        assert_eq!(ids, ["a", "b"]);
        assert_eq!(label_depth_and_name("Parent/Mid/Leaf"), (2, "Leaf"));
        assert_eq!(label_depth_and_name("Flat"), (0, "Flat"));
    }

    #[test]
    fn system_views_open_the_right_view() {
        assert_eq!(view_for("inbox", "INBOX", "Inbox"), View::Inbox);
        assert_eq!(view_for("drafts", "", "Drafts"), View::Drafts);
        assert_eq!(view_for("snoozed", "", "Snoozed"), View::Snoozed);
        assert_eq!(view_for("sent", "SENT", "Sent"), View::Label { label_id: "SENT".into(), label_name: "Sent".into() });
        assert_eq!(SYSTEM_VIEWS.len(), 14);
        let counts = ViewCounts { inbox: 3, trash: 9, ..Default::default() };
        assert_eq!(folder_count(&counts, "inbox"), 3);
        assert_eq!(folder_count(&counts, "trash"), 9);
        assert_eq!(folder_count(&counts, "nope"), 0);
    }

    #[test]
    fn active_view_matching() {
        let l = |id: &str| View::Label { label_id: id.into(), label_name: "x".into() };
        assert!(is_active(&View::Inbox, &View::Inbox));
        assert!(!is_active(&View::Inbox, &View::Drafts));
        assert!(is_active(&l("A"), &l("A")));
        assert!(!is_active(&l("A"), &l("B")));
    }

    #[test]
    fn pages_and_bulk_toasts() {
        crate::i18n::set_language(AppLanguage::En);
        assert_eq!(page_label(0, 234, 50), "1–50 of 234");
        assert_eq!(page_label(4, 234, 50), "201–234 of 234");
        assert_eq!(page_label(0, 0, 50), "0 of 0");
        assert_eq!(bulk_toast(BulkAction::Archive, 3, 3), "Conversations archived");
        assert_eq!(bulk_toast(BulkAction::Trash, 2, 3), "2 of 3 moved to Trash — retry the rest");
        assert_eq!(bulk_toast(BulkAction::MarkRead, 1, 4), "1 of 4 marked as read — retry the rest");
    }

    #[test]
    fn hex_and_initials() {
        assert_eq!(hex_u32("#1a73e8"), Some(0x1a73e8));
        assert_eq!(hex_u32("1a73e8"), None);
        assert_eq!(hex_u32("#12"), None);
        assert_eq!(initial_of("ada"), "A");
        assert_eq!(initial_of(""), "");
    }
}
