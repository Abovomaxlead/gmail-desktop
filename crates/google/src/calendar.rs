//! Free/busy lookup and the pure slot maths behind the compose "propose times"
//! picker. `workday_windows` turns "the next N workdays, 09:00-17:00 local" into
//! absolute intervals (the one place local time and DST are reasoned about) and
//! `open_slots` subtracts busy intervals from those windows and chunks the
//! remainder into fixed-length slots. `FreeBusyClient` wraps the Calendar
//! freebusy.query endpoint. Read-only: nothing here creates or edits events.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Datelike, Days, LocalResult, NaiveDate, SecondsFormat, TimeZone, Utc, Weekday};
use gn_core::Interval;
use serde::Deserialize;
use serde_json::json;

use crate::error::{GoogleError, GoogleResult};
use crate::gmail::client::TokenSource;
use crate::http::Http;

const BASE: &str = "https://www.googleapis.com/calendar/v3/freeBusy";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Workdays scanned by the "propose times" picker.
pub const PROPOSAL_DAYS: u32 = 7;
pub const WORKDAY_START_HOUR: u32 = 9;
pub const WORKDAY_END_HOUR: u32 = 17;
pub const SLOT_MINUTES: i64 = 30;

/// Epoch ms of `hour`:00 local on `date` (hour 24 = next midnight). A wall-clock
/// time skipped by a DST jump moves forward like JS `setHours`; an ambiguous one
/// takes its first occurrence.
fn local_at<Tz: TimeZone>(tz: &Tz, date: NaiveDate, hour: u32) -> Option<i64> {
    let (date, hour) = if hour >= 24 { (date.checked_add_days(Days::new(1))?, hour - 24) } else { (date, hour) };
    let naive = date.and_hms_opt(hour, 0, 0)?;
    match tz.from_local_datetime(&naive) {
        LocalResult::Single(d) => Some(d.timestamp_millis()),
        LocalResult::Ambiguous(first, _) => Some(first.timestamp_millis()),
        LocalResult::None => {
            let shifted = naive + chrono::Duration::hours(1);
            tz.from_local_datetime(&shifted).earliest().map(|d| d.timestamp_millis())
        }
    }
}

/// Local-time working windows for the next `days` calendar days, weekends
/// skipped and the first window clipped to `now_ms`, in time zone `tz`. Building
/// each window from a local calendar date (rather than adding fixed offsets) is
/// what keeps this correct across a DST transition: 09:00 stays 09:00 wall-clock
/// either side of it.
pub fn workday_windows_in<Tz: TimeZone>(
    tz: &Tz,
    now_ms: i64,
    days: u32,
    start_hour: u32,
    end_hour: u32,
) -> Vec<Interval> {
    let Some(now) = tz.timestamp_millis_opt(now_ms).single() else { return Vec::new() };
    let today = now.date_naive();
    let mut out = Vec::new();
    for i in 0..days {
        // Calendar-day arithmetic, not now + i * DAY_MS: adding a fixed 24h
        // drifts across a DST transition, repeating one local date and dropping
        // the last day of the span.
        let Some(date) = today.checked_add_days(Days::new(u64::from(i))) else { break };
        if matches!(date.weekday(), Weekday::Sat | Weekday::Sun) {
            continue;
        }
        let (Some(start), Some(end)) = (local_at(tz, date, start_hour), local_at(tz, date, end_hour)) else {
            continue;
        };
        let from = start.max(now_ms);
        if from < end {
            out.push(Interval { start: from, end });
        }
    }
    out
}

/// [`workday_windows_in`] in the machine's local time zone.
pub fn workday_windows(now_ms: i64, days: u32, start_hour: u32, end_hour: u32) -> Vec<Interval> {
    workday_windows_in(&chrono::Local, now_ms, days, start_hour, end_hour)
}

// Merge overlapping/adjacent intervals so subtraction cannot double-count.
fn merge(intervals: &[Interval]) -> Vec<Interval> {
    let mut sorted = intervals.to_vec();
    sorted.sort_by_key(|i| i.start);
    let mut out: Vec<Interval> = Vec::new();
    for cur in sorted {
        match out.last_mut() {
            Some(last) if cur.start <= last.end => last.end = last.end.max(cur.end),
            _ => out.push(cur),
        }
    }
    out
}

// Subtract `busy` from each window, then chunk what is left into slots of
// `slot_minutes`. A trailing remainder shorter than a full slot is dropped:
// offering a 12-minute meeting is worse than offering nothing.
pub fn open_slots(windows: &[Interval], busy: &[Interval], slot_minutes: i64) -> Vec<Interval> {
    let slot_ms = slot_minutes * 60 * 1000;
    // A zero or negative slot length would make the chunking loops below never
    // advance past their bound: an infinite loop, not a wrong answer. Callers
    // hardcode 30 today, but this is exported and the slot length is slated to
    // become configurable, so refuse the input rather than hang.
    if slot_ms <= 0 {
        return Vec::new();
    }
    let blocked = merge(busy);
    let mut out = Vec::new();
    let mut chunk = |from: i64, limit: i64| {
        let mut s = from;
        while s + slot_ms <= limit {
            out.push(Interval { start: s, end: s + slot_ms });
            s += slot_ms;
        }
    };
    for w in windows {
        let mut cursor = w.start;
        for b in &blocked {
            if b.end <= cursor || b.start >= w.end {
                continue;
            }
            chunk(cursor, b.start.min(w.end));
            cursor = cursor.max(b.end);
        }
        chunk(cursor, w.end);
    }
    out
}

#[derive(Deserialize)]
struct FreeBusyResponse {
    #[serde(default)]
    calendars: std::collections::HashMap<String, CalendarBusy>,
}

#[derive(Deserialize, Default)]
struct CalendarBusy {
    #[serde(default)]
    busy: Vec<BusyRange>,
}

#[derive(Deserialize)]
struct BusyRange {
    start: String,
    end: String,
}

pub struct FreeBusyClient {
    tokens: Arc<dyn TokenSource>,
    http: Http,
    url: String,
}

impl FreeBusyClient {
    pub fn new(tokens: Arc<dyn TokenSource>) -> Self {
        Self { tokens, http: Http::new(REQUEST_TIMEOUT), url: BASE.to_owned() }
    }

    /// Point at a different endpoint (tests).
    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = url.into();
        self
    }

    /// Busy intervals of the primary calendar between the two epoch-ms instants.
    pub fn query(&self, time_min: i64, time_max: i64) -> GoogleResult<Vec<Interval>> {
        let iso = |ms: i64| {
            DateTime::<Utc>::from_timestamp_millis(ms)
                .map(|d| d.to_rfc3339_opts(SecondsFormat::Millis, true))
                .ok_or_else(|| GoogleError::other(format!("timestamp out of range: {ms}")))
        };
        let token = self.tokens.access_token(false)?;
        let body = json!({ "timeMin": iso(time_min)?, "timeMax": iso(time_max)?, "items": [{ "id": "primary" }] });
        let res = self.http.send(
            "POST",
            &self.url,
            Some(&token),
            Some(("application/json", body.to_string().into_bytes())),
        )?;
        if !res.ok() {
            return Err(GoogleError::http(res.status, res.text()));
        }
        let parsed: FreeBusyResponse = serde_json::from_slice(&res.body)
            .map_err(|e| GoogleError::other(format!("Calendar API: unexpected response: {e}")))?;
        let busy = parsed.calendars.get("primary").map(|c| c.busy.as_slice()).unwrap_or_default();
        // A range Google sent in an unparseable form is skipped rather than
        // poisoning the subtraction with NaN-like bounds.
        Ok(busy
            .iter()
            .filter_map(|b| {
                let start = DateTime::parse_from_rfc3339(&b.start).ok()?.timestamp_millis();
                let end = DateTime::parse_from_rfc3339(&b.end).ok()?.timestamp_millis();
                Some(Interval { start, end })
            })
            .collect())
    }

    /// Open 30-minute slots across the next seven workdays (09:00-17:00 local):
    /// the free/busy lookup plus slot maths behind "propose times".
    pub fn propose_slots(&self, now_ms: i64) -> GoogleResult<Vec<Interval>> {
        let windows = workday_windows(now_ms, PROPOSAL_DAYS, WORKDAY_START_HOUR, WORKDAY_END_HOUR);
        let Some(time_max) = windows.iter().map(|w| w.end).max() else { return Ok(Vec::new()) };
        let busy = self.query(now_ms, time_max)?;
        Ok(open_slots(&windows, &busy, SLOT_MINUTES))
    }
}

#[cfg(test)]
mod tests {
    use std::fmt;

    use chrono::{FixedOffset, NaiveDateTime, Offset, Timelike};

    use super::*;
    use crate::testutil::{Reply, ScriptedTokens, StubServer};

    const H: i64 = 60 * 60 * 1000;
    const M: i64 = 60 * 1000;

    // A fixed Monday 08:00 UTC (2026-07-27).
    fn mon_08() -> i64 {
        Utc.with_ymd_and_hms(2026, 7, 27, 8, 0, 0).unwrap().timestamp_millis()
    }

    fn iv(start: i64, end: i64) -> Interval {
        Interval { start, end }
    }

    fn win(start: i64, hours: f64) -> Interval {
        iv(start, start + (hours * H as f64) as i64)
    }

    #[test]
    fn an_empty_calendar_yields_back_to_back_slots_across_the_window() {
        let t = mon_08();
        let slots = open_slots(&[win(t, 2.0)], &[], 30);
        assert_eq!(slots.len(), 4);
        assert_eq!(slots[0], iv(t, t + 30 * M));
        assert_eq!(slots[3], iv(t + 90 * M, t + 2 * H));
    }

    #[test]
    fn a_busy_block_in_the_middle_splits_the_window() {
        let t = mon_08();
        let slots = open_slots(&[win(t, 2.0)], &[iv(t + 30 * M, t + 60 * M)], 30);
        assert_eq!(slots, vec![iv(t, t + 30 * M), iv(t + 60 * M, t + 90 * M), iv(t + 90 * M, t + 2 * H)]);
    }

    #[test]
    fn overlapping_busy_blocks_are_merged_not_double_subtracted() {
        let t = mon_08();
        let busy = [iv(t + 30 * M, t + 90 * M), iv(t + 60 * M, t + 120 * M)];
        assert_eq!(
            open_slots(&[win(t, 3.0)], &busy, 30),
            vec![iv(t, t + 30 * M), iv(t + 2 * H, t + 150 * M), iv(t + 150 * M, t + 3 * H)]
        );
    }

    #[test]
    fn adjacent_busy_blocks_leave_no_phantom_gap() {
        let t = mon_08();
        let busy = [iv(t, t + 30 * M), iv(t + 30 * M, t + 60 * M)];
        assert_eq!(open_slots(&[win(t, 2.0)], &busy, 30), vec![iv(t + 60 * M, t + 90 * M), iv(t + 90 * M, t + 2 * H)]);
    }

    #[test]
    fn a_fully_busy_window_yields_nothing() {
        let t = mon_08();
        assert!(open_slots(&[win(t, 2.0)], &[win(t, 2.0)], 30).is_empty());
    }

    #[test]
    fn a_busy_block_covering_the_whole_day_yields_nothing() {
        let t = mon_08();
        assert!(open_slots(&[win(t, 2.0)], &[iv(t - 8 * H, t + 16 * H)], 30).is_empty());
    }

    #[test]
    fn a_remainder_shorter_than_the_slot_length_is_dropped() {
        let t = mon_08();
        assert_eq!(open_slots(&[win(t, 2.0)], &[iv(t + 40 * M, t + 2 * H)], 30), vec![iv(t, t + 30 * M)]);
    }

    #[test]
    fn busy_blocks_outside_the_window_are_ignored() {
        let t = mon_08();
        assert_eq!(open_slots(&[win(t, 1.0)], &[iv(t - 3 * H, t - H)], 30).len(), 2);
    }

    #[test]
    fn a_non_positive_slot_length_yields_no_slots_instead_of_looping_forever() {
        // slot length is hardcoded to 30 by the backend today, but open_slots is
        // public and a configurable slot length is a planned iteration: a zero or
        // negative length must terminate, not spin.
        let t = mon_08();
        assert!(open_slots(&[win(t, 2.0)], &[], 0).is_empty());
        assert!(open_slots(&[win(t, 2.0)], &[], -30).is_empty());
        assert!(open_slots(&[win(t, 2.0)], &[win(t + 30 * M, 0.5)], 0).is_empty());
    }

    fn weekday_of(tz: &impl TimeZone, ms: i64) -> Weekday {
        tz.timestamp_millis_opt(ms).unwrap().weekday()
    }

    #[test]
    fn workday_windows_skip_weekends() {
        // Friday 2026-07-31 06:00 UTC: the next 4 days cover Sat and Sun.
        let fri = Utc.with_ymd_and_hms(2026, 7, 31, 6, 0, 0).unwrap().timestamp_millis();
        let windows = workday_windows(fri, 4, 9, 17);
        for w in &windows {
            let d = weekday_of(&chrono::Local, w.start);
            assert!(!matches!(d, Weekday::Sat | Weekday::Sun));
        }
        let windows = workday_windows_in(&Utc, fri, 4, 9, 17);
        assert_eq!(windows.iter().map(|w| weekday_of(&Utc, w.start)).collect::<Vec<_>>(), vec![Weekday::Fri, Weekday::Mon]);
    }

    #[test]
    fn workday_windows_clip_the_first_window_when_the_day_is_underway() {
        let midday = Utc.with_ymd_and_hms(2026, 7, 27, 12, 0, 0).unwrap().timestamp_millis();
        let windows = workday_windows_in(&Utc, midday, 1, 9, 17);
        assert_eq!(windows, vec![iv(midday, midday + 5 * H)]);
        assert!(workday_windows(midday, 1, 9, 17).first().is_none_or(|w| w.start >= midday));
    }

    #[test]
    fn workday_windows_drop_a_day_that_is_already_over() {
        // 20:00 is past a 17:00 end, so today contributes no window.
        let evening = Utc.with_ymd_and_hms(2026, 7, 27, 20, 0, 0).unwrap().timestamp_millis();
        assert!(workday_windows_in(&Utc, evening, 1, 9, 17).is_empty());
    }

    #[test]
    fn every_produced_window_has_positive_length() {
        let start = Utc.with_ymd_and_hms(2026, 7, 27, 6, 0, 0).unwrap().timestamp_millis();
        for windows in [workday_windows(start, 7, 9, 17), workday_windows_in(&Utc, start, 7, 9, 17)] {
            assert!(!windows.is_empty());
            assert!(windows.iter().all(|w| w.end > w.start));
        }
    }

    #[test]
    fn a_fixed_offset_zone_builds_windows_in_that_zone() {
        let tz = FixedOffset::east_opt(2 * 3600).unwrap();
        let now = tz.with_ymd_and_hms(2026, 7, 27, 7, 0, 0).unwrap().timestamp_millis();
        let w = workday_windows_in(&tz, now, 1, 9, 17);
        assert_eq!(w.len(), 1);
        assert_eq!(tz.timestamp_millis_opt(w[0].start).unwrap().hour(), 9);
        assert_eq!(tz.timestamp_millis_opt(w[0].end).unwrap().hour(), 17);
    }

    /// Western-European time (CET/CEST): +1h, +2h from the last Sunday of March
    /// 01:00 UTC to the last Sunday of October 01:00 UTC. Lets the DST tests run
    /// on any machine regardless of its own time zone.
    #[derive(Clone, Copy, Debug)]
    struct Europe;

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct EuOffset(i32);

    impl fmt::Display for EuOffset {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "{}", if self.0 == 7200 { "CEST" } else { "CET" })
        }
    }

    impl Offset for EuOffset {
        fn fix(&self) -> FixedOffset {
            FixedOffset::east_opt(self.0).unwrap()
        }
    }

    fn last_sunday(year: i32, month: u32) -> NaiveDate {
        let mut d = NaiveDate::from_ymd_opt(year, month, 31).unwrap();
        while d.weekday() != Weekday::Sun {
            d = d.pred_opt().unwrap();
        }
        d
    }

    impl Europe {
        fn offset_at_utc(utc: &NaiveDateTime) -> EuOffset {
            let y = utc.year();
            let start = last_sunday(y, 3).and_hms_opt(1, 0, 0).unwrap();
            let end = last_sunday(y, 10).and_hms_opt(1, 0, 0).unwrap();
            EuOffset(if *utc >= start && *utc < end { 7200 } else { 3600 })
        }
    }

    impl TimeZone for Europe {
        type Offset = EuOffset;

        fn from_offset(_: &EuOffset) -> Self {
            Europe
        }

        fn offset_from_local_date(&self, local: &NaiveDate) -> LocalResult<EuOffset> {
            self.offset_from_local_datetime(&local.and_hms_opt(12, 0, 0).unwrap())
        }

        fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> LocalResult<EuOffset> {
            let candidates: Vec<EuOffset> = [7200, 3600]
                .into_iter()
                .map(EuOffset)
                .filter(|o| Self::offset_at_utc(&(*local - chrono::Duration::seconds(i64::from(o.0)))) == *o)
                .collect();
            match candidates.as_slice() {
                [] => LocalResult::None,
                [one] => LocalResult::Single(*one),
                [a, b] => LocalResult::Ambiguous(*a, *b),
                _ => unreachable!(),
            }
        }

        fn offset_from_utc_date(&self, utc: &NaiveDate) -> EuOffset {
            Self::offset_at_utc(&utc.and_hms_opt(12, 0, 0).unwrap())
        }

        fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> EuOffset {
            Self::offset_at_utc(utc)
        }
    }

    fn eu_ms(y: i32, m: u32, d: u32, h: u32, min: u32) -> i64 {
        Europe.with_ymd_and_hms(y, m, d, h, min, 0).unwrap().timestamp_millis()
    }

    fn assert_full_week(start: i64) {
        let windows = workday_windows_in(&Europe, start, 7, 9, 17);
        assert_eq!(windows.len(), 5, "{windows:?}");
        let dates: std::collections::BTreeSet<_> =
            windows.iter().map(|w| Europe.timestamp_millis_opt(w.start).unwrap().date_naive()).collect();
        assert_eq!(dates.len(), 5, "no repeated day");
        // The whole point of building from a local date: 09:00 and 17:00 stay
        // wall-clock either side of the transition.
        for w in &windows {
            assert_eq!(Europe.timestamp_millis_opt(w.start).unwrap().hour(), 9);
            assert_eq!(Europe.timestamp_millis_opt(w.end).unwrap().hour(), 17);
        }
    }

    #[test]
    fn keeps_a_full_working_week_across_the_autumn_dst_fall_back() {
        // 2026-10-25 is the EU fall-back. Starting early on the Friday before it,
        // fixed 24h steps would repeat Sunday and drop the final Thursday.
        assert_full_week(eu_ms(2026, 10, 23, 0, 30));
    }

    #[test]
    fn keeps_a_full_working_week_across_the_spring_dst_jump_forward() {
        assert_full_week(eu_ms(2026, 3, 27, 0, 30));
    }

    #[test]
    fn the_europe_test_zone_models_the_transitions() {
        // Fall-back day is 25h long, spring-forward day 23h.
        let day = |y, m, d| eu_ms(y, m, d + 1, 0, 0) - eu_ms(y, m, d, 0, 0);
        assert_eq!(day(2026, 10, 25), 25 * H);
        assert_eq!(day(2026, 3, 29), 23 * H);
        assert_eq!(day(2026, 7, 1), 24 * H);
    }

    #[test]
    fn a_wall_clock_time_skipped_by_dst_moves_forward() {
        // 02:30 does not exist on 2026-03-29 in Europe; the helper lands on 03:30.
        let date = NaiveDate::from_ymd_opt(2026, 3, 29).unwrap();
        let ms = local_at(&Europe, date, 2).unwrap();
        assert_eq!(Europe.timestamp_millis_opt(ms).unwrap().hour(), 3);
    }

    #[test]
    fn hour_24_is_the_next_midnight() {
        let date = NaiveDate::from_ymd_opt(2026, 7, 27).unwrap();
        assert_eq!(local_at(&Utc, date, 24), Some(local_at(&Utc, date.succ_opt().unwrap(), 0).unwrap()));
    }

    fn client(server: &StubServer) -> FreeBusyClient {
        FreeBusyClient::new(ScriptedTokens::new(&["tok"])).with_url(format!("{}/calendar/v3/freeBusy", server.url))
    }

    #[test]
    fn query_posts_the_primary_calendar_range_and_parses_busy_intervals() {
        let server = StubServer::script(vec![Reply::json(
            200,
            json!({"calendars": {"primary": {"busy": [
                {"start": "2026-07-27T09:00:00Z", "end": "2026-07-27T10:30:00+00:00"},
                {"start": "garbage", "end": "2026-07-27T11:00:00Z"}
            ]}}}),
        )]);
        let t = mon_08();
        let busy = client(&server).query(t, t + 8 * H).unwrap();
        assert_eq!(busy, vec![iv(t + H, t + 150 * M)]);
        let req = &server.requests()[0];
        assert_eq!(req.method, "POST");
        assert_eq!(req.header("authorization"), Some("Bearer tok"));
        assert_eq!(
            req.json(),
            json!({"timeMin": "2026-07-27T08:00:00.000Z", "timeMax": "2026-07-27T16:00:00.000Z", "items": [{"id": "primary"}]})
        );
    }

    #[test]
    fn query_without_calendars_is_empty() {
        let server = StubServer::script(vec![Reply::json(200, json!({}))]);
        assert!(client(&server).query(0, H).unwrap().is_empty());
    }

    #[test]
    fn query_errors_carry_status_and_scope_classification() {
        let server = StubServer::script(vec![Reply::json(
            403,
            json!({"error": {"errors": [{"reason": "insufficientPermissions"}]}}),
        )]);
        let e = client(&server).query(0, H).unwrap_err();
        assert_eq!(e.status, Some(403));
        assert!(e.is_scope_insufficient());

        let server = StubServer::script(vec![Reply::text(403, "forbidden")]);
        assert!(!client(&server).query(0, H).unwrap_err().is_scope_insufficient());
    }

    #[test]
    fn propose_slots_subtracts_busy_time_from_the_workweek_windows() {
        // Whole days are busy: nothing is proposed.
        let server = StubServer::script(vec![Reply::json(
            200,
            json!({"calendars": {"primary": {"busy": [
                {"start": "2000-01-01T00:00:00Z", "end": "2100-01-01T00:00:00Z"}]}}}),
        )]);
        assert!(client(&server).propose_slots(mon_08()).unwrap().is_empty());
        // Empty calendar: slots exist and are all 30 minutes long.
        let server = StubServer::script(vec![Reply::json(200, json!({"calendars": {"primary": {}}}))]);
        let slots = client(&server).propose_slots(mon_08()).unwrap();
        assert!(!slots.is_empty());
        assert!(slots.iter().all(|s| s.end - s.start == 30 * M));
    }
}
