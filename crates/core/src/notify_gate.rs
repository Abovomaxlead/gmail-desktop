//! Notification gating logic: decides whether a fresh-mail notification should
//! fire right now given a Do Not Disturb flag and a (possibly
//! overnight-wrapping) quiet-hours window.

use chrono::Timelike;

use crate::settings::{QuietHours, Settings};

/// The slice of `Settings` the gate reads.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NotifyGateSettings {
    pub dnd: bool,
    pub quiet_hours: QuietHours,
}

impl From<&Settings> for NotifyGateSettings {
    fn from(s: &Settings) -> Self {
        Self { dnd: s.dnd, quiet_hours: s.quiet_hours.clone() }
    }
}

/// Whether a fresh-mail notification should be dispatched right now.
///
/// - `dnd` wins over everything: true means never notify, regardless of quiet hours.
/// - Quiet hours are evaluated against the LOCAL time of `now`. The window is
///   start-inclusive, end-exclusive: `start` itself is suppressed, `end` itself
///   is allowed again.
/// - Windows may wrap past midnight (e.g. 22:00 -> 08:00): the suppressed range
///   is [start, 24:00) union [00:00, end).
/// - `start == end` denotes an empty window (there is no way to express
///   "suppress all day" this way) — treated as disabled even if `enabled`.
/// - An unparseable "HH:MM" disables the window.
pub fn notifications_allowed(s: &NotifyGateSettings, now: &impl Timelike) -> bool {
    if s.dnd {
        return false;
    }
    if !s.quiet_hours.enabled {
        return true;
    }
    let (Some(start), Some(end)) = (to_minutes(&s.quiet_hours.start), to_minutes(&s.quiet_hours.end)) else {
        return true;
    };
    if start == end {
        return true; // empty window == disabled
    }
    let t = now.hour() * 60 + now.minute();
    let in_window = if start < end { t >= start && t < end } else { t >= start || t < end }; // overnight wrap
    !in_window
}

fn to_minutes(hhmm: &str) -> Option<u32> {
    let (h, m) = hhmm.split_once(':')?;
    Some(h.trim().parse::<u32>().ok()? * 60 + m.trim().parse::<u32>().ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveTime;

    fn at(hhmm: &str) -> NaiveTime {
        NaiveTime::parse_from_str(hhmm, "%H:%M").unwrap()
    }

    fn gate(dnd: bool, enabled: bool, start: &str, end: &str) -> NotifyGateSettings {
        NotifyGateSettings { dnd, quiet_hours: QuietHours { enabled, start: start.into(), end: end.into() } }
    }

    #[test]
    fn table() {
        let cases: [(&str, bool, bool, &str, &str, &str, bool); 13] = [
            ("dnd wins over an otherwise-open window", true, false, "22:00", "08:00", "12:00", false),
            ("dnd wins over an otherwise-suppressed window", true, true, "22:00", "08:00", "23:00", false),
            ("quiet hours disabled -> always allowed", false, false, "22:00", "08:00", "23:00", true),
            ("same-day: inside suppressed", false, true, "12:00", "14:00", "13:00", false),
            ("same-day: outside allowed", false, true, "12:00", "14:00", "15:00", true),
            ("same-day: start inclusive", false, true, "12:00", "14:00", "12:00", false),
            ("same-day: end exclusive", false, true, "12:00", "14:00", "14:00", true),
            ("overnight: before midnight suppressed", false, true, "22:00", "08:00", "23:30", false),
            ("overnight: after midnight suppressed", false, true, "22:00", "08:00", "00:30", false),
            ("overnight: daytime allowed", false, true, "22:00", "08:00", "12:00", true),
            ("overnight: start inclusive", false, true, "22:00", "08:00", "22:00", false),
            ("overnight: end exclusive", false, true, "22:00", "08:00", "08:00", true),
            ("start == end is an empty window", false, true, "09:00", "09:00", "09:00", true),
        ];
        for (name, dnd, enabled, start, end, now, expected) in cases {
            assert_eq!(notifications_allowed(&gate(dnd, enabled, start, end), &at(now)), expected, "{name}");
        }
    }

    #[test]
    fn unparseable_window_is_disabled() {
        assert!(notifications_allowed(&gate(false, true, "late", "08:00"), &at("23:00")));
    }
}
