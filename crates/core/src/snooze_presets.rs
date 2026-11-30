//! Computes the snooze preset options (Later today / Tomorrow / Next week) with
//! their resolved local-time timestamps, shared by the thread row's hover menu,
//! the context menu and the `b` shortcut. Pure — the clock is injected so tests
//! can pin a fixed date.

use chrono::{Datelike, Duration, Local, NaiveDateTime, NaiveTime, TimeZone};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnoozePresetId {
    LaterToday,
    Tomorrow,
    NextWeek,
}

impl SnoozePresetId {
    /// Stable id string (`laterToday` / `tomorrow` / `nextWeek`) used in menu item ids.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LaterToday => "laterToday",
            Self::Tomorrow => "tomorrow",
            Self::NextWeek => "nextWeek",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnoozePreset {
    pub id: SnoozePresetId,
    /// i18n key of the preset's label.
    pub label_key: &'static str,
    /// Wake time, epoch milliseconds.
    pub at: i64,
}

/// A local wall-clock time as epoch ms; a time skipped by a DST jump moves an hour on.
fn local_ms(naive: NaiveDateTime) -> i64 {
    let tz = Local;
    tz.from_local_datetime(&naive)
        .earliest()
        .or_else(|| tz.from_local_datetime(&(naive + Duration::hours(1))).earliest())
        .map_or_else(|| naive.and_utc().timestamp_millis(), |d| d.timestamp_millis())
}

/// The three presets in menu order: +3h, tomorrow 09:00, next Monday 09:00.
pub fn snooze_presets(now_ms: i64) -> [SnoozePreset; 3] {
    let now = chrono::DateTime::from_timestamp_millis(now_ms)
        .unwrap_or_default()
        .with_timezone(&Local)
        .naive_local();
    let nine = NaiveTime::from_hms_opt(9, 0, 0).unwrap_or_default();

    let later = now + Duration::hours(3);
    let tomorrow = (now.date() + Duration::days(1)).and_time(nine);
    let dow = i64::from(now.weekday().num_days_from_sunday());
    let to_monday = match (8 - dow) % 7 {
        0 => 7,
        n => n,
    };
    let next_week = (now.date() + Duration::days(to_monday)).and_time(nine);

    [
        SnoozePreset { id: SnoozePresetId::LaterToday, label_key: "threadList.snoozeLaterToday", at: local_ms(later) },
        SnoozePreset { id: SnoozePresetId::Tomorrow, label_key: "threadList.snoozeTomorrow", at: local_ms(tomorrow) },
        SnoozePreset { id: SnoozePresetId::NextWeek, label_key: "threadList.snoozeNextWeek", at: local_ms(next_week) },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::test_en::t;
    use chrono::{DateTime, Timelike};

    /// Wednesday 2026-01-07, noon local.
    fn now() -> i64 {
        Local.with_ymd_and_hms(2026, 1, 7, 12, 0, 0).unwrap().timestamp_millis()
    }

    fn local(at: i64) -> DateTime<Local> {
        DateTime::from_timestamp_millis(at).unwrap().with_timezone(&Local)
    }

    fn find(id: SnoozePresetId) -> SnoozePreset {
        snooze_presets(now()).into_iter().find(|p| p.id == id).unwrap()
    }

    #[test]
    fn three_presets_with_stable_ids_in_menu_order() {
        let ids: Vec<_> = snooze_presets(now()).iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["laterToday", "tomorrow", "nextWeek"]);
    }

    #[test]
    fn later_today_is_exactly_three_hours_out() {
        assert_eq!(find(SnoozePresetId::LaterToday).at, now() + 3 * 60 * 60 * 1000);
    }

    #[test]
    fn tomorrow_is_the_next_calendar_day_at_nine() {
        let d = local(find(SnoozePresetId::Tomorrow).at);
        assert_eq!((d.year(), d.month0(), d.day()), (2026, 0, 8));
        assert_eq!((d.hour(), d.minute()), (9, 0));
    }

    #[test]
    fn next_week_is_the_following_monday_at_nine() {
        let d = local(find(SnoozePresetId::NextWeek).at);
        assert_eq!(d.weekday().num_days_from_sunday(), 1);
        assert_eq!((d.year(), d.month0(), d.day()), (2026, 0, 12));
        assert_eq!((d.hour(), d.minute()), (9, 0));
    }

    #[test]
    fn a_monday_snoozes_to_the_monday_after() {
        let monday = Local.with_ymd_and_hms(2026, 1, 12, 8, 0, 0).unwrap().timestamp_millis();
        let d = local(snooze_presets(monday)[2].at);
        assert_eq!((d.month0(), d.day()), (0, 19));
    }

    #[test]
    fn labels_resolve_through_i18n() {
        let labels: Vec<_> = snooze_presets(now()).iter().map(|p| t(p.label_key, &[])).collect();
        assert_eq!(labels, ["Later today (+3h)", "Tomorrow 9:00", "Next week Mon 9:00"]);
    }
}
