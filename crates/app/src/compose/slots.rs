//! "Propose times": Google Calendar "create event" template links for the slots the user offers, the
//! per-day grouping the picker shows, and the text block inserted into the body. Port of
//! `shared/calendarUrl.ts` and the helpers inside `TimeSlotPicker.tsx` / `Composer.tsx`. Nothing is
//! booked or held on the sender's calendar: the recipient opens a prefilled event form.

use chrono::{DateTime, Datelike, Local, TimeZone, Timelike, Utc};
use gn_core::Interval;
use gn_core::settings::AppLanguage;

use super::markdown::escape_link_text;

const RENDER: &str = "https://calendar.google.com/calendar/render";

/// Calendar wants basic-format UTC: `20260727T090000Z`.
fn compact_utc(ms: i64) -> String {
    Utc.timestamp_millis_opt(ms).single().map_or_else(String::new, |d| d.format("%Y%m%dT%H%M%SZ").to_string())
}

/// `application/x-www-form-urlencoded` encoding (what `URLSearchParams` writes).
fn form_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The prefilled "new event" link for one slot.
pub fn template_event_url(title: &str, start: i64, end: i64) -> String {
    format!("{RENDER}?action=TEMPLATE&text={}&dates={}%2F{}", form_encode(title), compact_utc(start), compact_utc(end))
}

fn local(ms: i64) -> Option<DateTime<Local>> {
    Local.timestamp_millis_opt(ms).single()
}

/// `HH:MM` in the local time zone.
pub fn time_label(ms: i64) -> String {
    local(ms).map_or_else(String::new, |d| format!("{:02}:{:02}", d.hour(), d.minute()))
}

const WEEKDAYS_EN: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const WEEKDAYS_NL: [&str; 7] = ["zondag", "maandag", "dinsdag", "woensdag", "donderdag", "vrijdag", "zaterdag"];
const MONTHS_EN: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_NL: [&str; 12] =
    ["januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus", "september", "oktober", "november", "december"];

fn weekday_name(d: &DateTime<Local>, lang: AppLanguage) -> String {
    let table = if lang == AppLanguage::Nl { WEEKDAYS_NL } else { WEEKDAYS_EN };
    table[d.weekday().num_days_from_sunday() as usize].to_string()
}

fn month_name(d: &DateTime<Local>, lang: AppLanguage) -> String {
    let table = if lang == AppLanguage::Nl { MONTHS_NL } else { MONTHS_EN };
    table[d.month0() as usize].to_string()
}

fn short(s: &str) -> String {
    s.chars().take(3).collect()
}

/// Column heading of a day, e.g. `Mon 27 Jul`.
pub fn day_label(ms: i64, lang: AppLanguage) -> String {
    local(ms).map_or_else(String::new, |d| format!("{} {} {}", short(&weekday_name(&d, lang)), d.day(), short(&month_name(&d, lang))))
}

/// The text of one proposed time, e.g. `Monday 27 July 14:00`.
pub fn slot_label(ms: i64, lang: AppLanguage) -> String {
    local(ms).map_or_else(String::new, |d| format!("{} {} {} {}", weekday_name(&d, lang), d.day(), month_name(&d, lang), time_label(ms)))
}

/// Slots grouped by local calendar day, in slot order.
pub fn group_by_day(slots: &[Interval]) -> Vec<(String, Vec<Interval>)> {
    let mut days: Vec<(String, Vec<Interval>)> = Vec::new();
    for slot in slots {
        let key = local(slot.start).map_or_else(String::new, |d| format!("{}-{}-{}", d.year(), d.month0(), d.day()));
        match days.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => v.push(*slot),
            None => days.push((key, vec![*slot])),
        }
    }
    days
}

/// The Markdown block inserted for the chosen slots: an intro line and one link per slot.
pub fn proposal_markdown(slots: &[Interval], title: &str, intro: &str, lang: AppLanguage) -> String {
    let items: Vec<String> = slots
        .iter()
        .map(|s| format!("- [{}]({})", escape_link_text(&slot_label(s.start, lang)), template_event_url(title, s.start, s.end)))
        .collect();
    format!("{intro}\n\n{}\n", items.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_url_matches_the_calendar_template_format() {
        let url = template_event_url("Lunch & more", 1_785_142_800_000, 1_785_146_400_000);
        assert_eq!(url, "https://calendar.google.com/calendar/render?action=TEMPLATE&text=Lunch+%26+more&dates=20260727T090000Z%2F20260727T100000Z");
    }

    #[test]
    fn groups_slots_per_day_in_order() {
        let day = 24 * 3_600_000;
        let base = 1_785_142_800_000;
        let slots = [
            Interval { start: base, end: base + 1_800_000 },
            Interval { start: base + 3_600_000, end: base + 5_400_000 },
            Interval { start: base + 2 * day, end: base + 2 * day + 1_800_000 },
        ];
        let days = group_by_day(&slots);
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].1.len(), 2);
        assert_eq!(days[1].1.len(), 1);
    }

    #[test]
    fn proposal_lists_one_link_per_slot() {
        let slots = [Interval { start: 1_785_142_800_000, end: 1_785_146_400_000 }];
        let md = proposal_markdown(&slots, "Sync", "These times work:", AppLanguage::En);
        assert!(md.starts_with("These times work:\n\n- ["), "{md}");
        assert!(md.contains("](https://calendar.google.com/calendar/render?action=TEMPLATE&text=Sync&dates="), "{md}");
        assert!(md.ends_with(")\n"));
    }
}
