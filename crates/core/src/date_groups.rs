//! Thread-list date grouping. Classifies message timestamps into
//! Today/Yesterday/This week/Earlier buckets (relative to an injectable "now",
//! in the local time zone) and partitions a list of threads into those groups
//! in a fixed display order, dropping empty groups. Also the priority-section
//! grouping for the non-default inbox types.

use chrono::{DateTime, Local, NaiveDate};

use crate::settings::InboxType;
use crate::types::{SnoozedThread, ThreadRow};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DateGroupLabel {
    Today,
    Yesterday,
    ThisWeek,
    Earlier,
}

impl DateGroupLabel {
    /// The stable English token the UI maps to an i18n key.
    pub fn token(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Yesterday => "Yesterday",
            Self::ThisWeek => "This week",
            Self::Earlier => "Earlier",
        }
    }
}

/// Section tokens for the non-default inbox types. Like the date tokens, the
/// English string doubles as a stable lookup id mapped to an i18n key in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InboxSectionLabel {
    Unread,
    Starred,
    Important,
    EverythingElse,
}

impl InboxSectionLabel {
    pub fn token(self) -> &'static str {
        match self {
            Self::Unread => "Unread",
            Self::Starred => "Starred",
            Self::Important => "Important",
            Self::EverythingElse => "Everything else",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupLabel {
    Date(DateGroupLabel),
    Section(InboxSectionLabel),
}

impl GroupLabel {
    pub fn token(self) -> &'static str {
        match self {
            Self::Date(d) => d.token(),
            Self::Section(s) => s.token(),
        }
    }
}

/// Fixed render order for thread-list date group headers; only non-empty groups are shown.
pub const DATE_GROUP_ORDER: [DateGroupLabel; 4] =
    [DateGroupLabel::Today, DateGroupLabel::Yesterday, DateGroupLabel::ThisWeek, DateGroupLabel::Earlier];

/// What the grouping helpers read from a thread-list row.
pub trait GroupableThread {
    fn last_message_at(&self) -> i64;
    fn unread(&self) -> bool;
    fn label_ids(&self) -> &[String];
}

impl GroupableThread for ThreadRow {
    fn last_message_at(&self) -> i64 {
        self.last_message_at
    }
    fn unread(&self) -> bool {
        self.unread
    }
    fn label_ids(&self) -> &[String] {
        &self.label_ids
    }
}

impl GroupableThread for SnoozedThread {
    fn last_message_at(&self) -> i64 {
        self.thread.last_message_at
    }
    fn unread(&self) -> bool {
        self.thread.unread
    }
    fn label_ids(&self) -> &[String] {
        &self.thread.label_ids
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group<'a, L, T> {
    pub label: L,
    pub items: Vec<&'a T>,
}

/// The local calendar day of an epoch-millisecond timestamp.
fn local_day(epoch_ms: i64) -> NaiveDate {
    DateTime::from_timestamp_millis(epoch_ms)
        .map_or(NaiveDate::MIN, |d| d.with_timezone(&Local).date_naive())
}

/// Classifies a message timestamp into a thread-list date group, relative to
/// `now` (injected for testability rather than read from the clock here).
///
/// Boundaries (calendar days in local time): Today = same calendar day as
/// `now` (or any future time); Yesterday = the previous calendar day; This week
/// = within the last 7 calendar days but not today/yesterday; Earlier = older.
pub fn date_group_for_timestamp(epoch_ms: i64, now: i64) -> DateGroupLabel {
    let diff_days = (local_day(now) - local_day(epoch_ms)).num_days();
    match diff_days {
        i64::MIN..=0 => DateGroupLabel::Today,
        1 => DateGroupLabel::Yesterday,
        2..=7 => DateGroupLabel::ThisWeek,
        _ => DateGroupLabel::Earlier,
    }
}

/// Partitions items into date groups, in the fixed [`DATE_GROUP_ORDER`],
/// dropping any group that ends up empty. Item order within each group is preserved.
pub fn group_by_date<T: GroupableThread>(items: &[T], now: i64) -> Vec<Group<'_, DateGroupLabel, T>> {
    DATE_GROUP_ORDER
        .iter()
        .filter_map(|&label| {
            let bucket: Vec<&T> =
                items.iter().filter(|i| date_group_for_timestamp(i.last_message_at(), now) == label).collect();
            (!bucket.is_empty()).then_some(Group { label, items: bucket })
        })
        .collect()
}

/// Groups the loaded thread page for display. For the default inbox type this
/// is the date-bucket grouping; the other types float a priority section
/// (unread / starred / important) above an "Everything else" section,
/// preserving input order within each. Empty sections are dropped.
pub fn group_threads<T: GroupableThread>(items: &[T], inbox_type: InboxType, now: i64) -> Vec<Group<'_, GroupLabel, T>> {
    let label = match inbox_type {
        InboxType::Default => {
            return group_by_date(items, now)
                .into_iter()
                .map(|g| Group { label: GroupLabel::Date(g.label), items: g.items })
                .collect();
        }
        InboxType::Unread => InboxSectionLabel::Unread,
        InboxType::Starred => InboxSectionLabel::Starred,
        InboxType::Important => InboxSectionLabel::Important,
    };
    let has = |t: &T, id: &str| t.label_ids().iter().any(|l| l == id);
    let hit = |t: &T| match label {
        InboxSectionLabel::Unread => t.unread(),
        InboxSectionLabel::Starred => has(t, "STARRED"),
        InboxSectionLabel::Important => has(t, "IMPORTANT"),
        InboxSectionLabel::EverythingElse => false,
    };
    let (primary, rest): (Vec<&T>, Vec<&T>) = items.iter().partition(|i| hit(i));
    let mut groups = Vec::new();
    if !primary.is_empty() {
        groups.push(Group { label: GroupLabel::Section(label), items: primary });
    }
    if !rest.is_empty() {
        groups.push(Group { label: GroupLabel::Section(InboxSectionLabel::EverythingElse), items: rest });
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    const DAY: i64 = 24 * 60 * 60 * 1000;

    fn local_ms(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
        Local.with_ymd_and_hms(y, mo, d, h, mi, 0).unwrap().timestamp_millis()
    }

    fn now() -> i64 {
        local_ms(2026, 7, 13, 15, 0)
    }

    #[test]
    fn classifies_today_and_yesterday() {
        assert_eq!(date_group_for_timestamp(local_ms(2026, 7, 13, 6, 0), now()), DateGroupLabel::Today);
        assert_eq!(date_group_for_timestamp(local_ms(2026, 7, 12, 23, 59), now()), DateGroupLabel::Yesterday);
    }

    #[test]
    fn classifies_this_week_boundaries() {
        assert_eq!(date_group_for_timestamp(now() - 2 * DAY, now()), DateGroupLabel::ThisWeek);
        assert_eq!(date_group_for_timestamp(local_ms(2026, 7, 6, 9, 0), now()), DateGroupLabel::ThisWeek);
        assert_eq!(date_group_for_timestamp(local_ms(2026, 7, 5, 23, 0), now()), DateGroupLabel::Earlier);
        assert_eq!(date_group_for_timestamp(local_ms(2026, 4, 2, 16, 40), now()), DateGroupLabel::Earlier);
    }

    #[test]
    fn future_timestamp_is_today() {
        assert_eq!(date_group_for_timestamp(now() + DAY, now()), DateGroupLabel::Today);
    }

    fn row(id: &str, at: i64, unread: bool, labels: &[&str]) -> ThreadRow {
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

    fn ids<L: Copy, T: GroupableThread + std::fmt::Debug>(gs: &[Group<'_, L, T>]) -> Vec<Vec<i64>> {
        gs.iter().map(|g| g.items.iter().map(|i| i.last_message_at()).collect()).collect()
    }

    #[test]
    fn group_by_date_buckets_in_fixed_order_dropping_empty_groups() {
        let n = now();
        let items = [row("a", n, false, &[]), row("b", n - 8 * DAY, false, &[]), row("c", n - DAY, false, &[]), row("d", n - 3 * DAY, false, &[])];
        let groups = group_by_date(&items, n);
        assert_eq!(
            groups.iter().map(|g| g.label).collect::<Vec<_>>(),
            [DateGroupLabel::Today, DateGroupLabel::Yesterday, DateGroupLabel::ThisWeek, DateGroupLabel::Earlier]
        );
        assert_eq!(ids(&groups), [vec![n], vec![n - DAY], vec![n - 3 * DAY], vec![n - 8 * DAY]]);
    }

    #[test]
    fn group_by_date_omits_empty_groups_and_handles_empty_input() {
        let n = now();
        let only_today = [row("a", n, false, &[])];
        let groups = group_by_date(&only_today, n);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].label, DateGroupLabel::Today);
        assert!(group_by_date::<ThreadRow>(&[], n).is_empty());
    }

    #[test]
    fn group_threads_default_is_date_grouping() {
        let n = now();
        let items = [row("a", n, false, &[]), row("b", n - 8 * DAY, false, &[])];
        let groups = group_threads(&items, InboxType::Default, n);
        assert_eq!(groups.iter().map(|g| g.label.token()).collect::<Vec<_>>(), ["Today", "Earlier"]);
    }

    #[test]
    fn group_threads_floats_a_priority_section_above_everything_else() {
        let n = now();
        let items = [
            row("a", n, false, &[]),
            row("b", n - 1, true, &[]),
            row("c", n - 2, false, &["STARRED"]),
            row("d", n - 3, true, &["IMPORTANT"]),
        ];
        let unread = group_threads(&items, InboxType::Unread, n);
        assert_eq!(unread.iter().map(|g| g.label.token()).collect::<Vec<_>>(), ["Unread", "Everything else"]);
        assert_eq!(unread[0].items.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["b", "d"]);
        assert_eq!(unread[1].items.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a", "c"]);
        let starred = group_threads(&items, InboxType::Starred, n);
        assert_eq!(starred[0].items.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["c"]);
        let important = group_threads(&items, InboxType::Important, n);
        assert_eq!(important[0].label.token(), "Important");
    }

    #[test]
    fn group_threads_drops_empty_sections() {
        let n = now();
        let items = [row("a", n, false, &[])];
        let g = group_threads(&items, InboxType::Unread, n);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].label, GroupLabel::Section(InboxSectionLabel::EverythingElse));
        assert!(group_threads::<ThreadRow>(&[], InboxType::Starred, n).is_empty());
    }
}
