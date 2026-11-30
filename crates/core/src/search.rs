//! Gmail-style search query tokenizer/parser: splits a query string into
//! quoted-aware tokens and extracts the operators the local store can evaluate
//! (from/to/cc/subject/label/in/category/filename, is:unread|read|starred|
//! important|muted, has:attachment, absolute after:/before: and relative
//! newer_than:/older_than: dates), `-` negation, and bare `OR` between
//! free-text terms. Anything unrecognized falls through as free text, so a
//! query is never rejected — and pressing Enter still runs the raw string
//! against Gmail, where the full operator set applies.

use std::sync::LazyLock;

use regex::Regex;

/// `in:` scope. `Anywhere` means "do not restrict", which is how a search
/// reaches spam and trash; the other values map onto system labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryScope {
    Inbox,
    Spam,
    Trash,
    Anywhere,
}

impl QueryScope {
    fn parse(v: &str) -> Option<Self> {
        match v.to_lowercase().as_str() {
            "inbox" => Some(Self::Inbox),
            "spam" => Some(Self::Spam),
            "trash" => Some(Self::Trash),
            "anywhere" => Some(Self::Anywhere),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedQuery {
    pub text: Vec<String>,
    /// Free-text terms the query excluded with a leading '-'.
    pub not_text: Vec<String>,
    /// True when the free-text terms should match ANY rather than ALL (bare `OR`).
    pub any_text: bool,
    pub from: Option<String>,
    pub to: Option<String>,
    pub cc: Option<String>,
    pub subject: Option<String>,
    pub label: Option<String>,
    pub not_label: Option<String>,
    /// Attachment filename fragment (`filename:report.pdf`).
    pub filename: Option<String>,
    pub unread: Option<bool>,
    pub starred: Option<bool>,
    pub important: Option<bool>,
    pub muted: Option<bool>,
    pub has_attachment: Option<bool>,
    pub scope: Option<QueryScope>,
    /// Epoch milliseconds.
    pub after: Option<i64>,
    /// Epoch milliseconds.
    pub before: Option<i64>,
}

static SLASH_DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{4})/(\d{1,2})/(\d{1,2})$").expect("slash date regex"));
static DASH_DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{4})-(\d{1,2})-(\d{1,2})$").expect("dash date regex"));
// Gmail's relative age: 2d, 3m, 1y.
static RELATIVE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(\d+)([dmy])$").expect("relative regex"));
static TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?:[^\s"]+"[^"]*"|"[^"]*"|[^\s"]+)+"#).expect("token regex"));

const DAY_MS: i64 = 86_400_000;

/// Days since 1970-01-01 of a proleptic Gregorian civil date (month 1..=12).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `Date.UTC(y, month0, d)` semantics: out-of-range months/days roll over.
fn date_utc(y: i64, month0: i64, d: i64) -> i64 {
    let y = y + month0.div_euclid(12);
    let m = month0.rem_euclid(12) + 1;
    (days_from_civil(y, m, 1) + d - 1) * DAY_MS
}

fn parse_date(v: &str) -> Option<i64> {
    let m = SLASH_DATE.captures(v).or_else(|| DASH_DATE.captures(v))?;
    let y: i64 = m[1].parse().ok()?;
    let mo: i64 = m[2].parse().ok()?;
    let d: i64 = m[3].parse().ok()?;
    // Date.UTC maps years 0..=99 onto 1900..=1999.
    let y = if y <= 99 { y + 1900 } else { y };
    Some(date_utc(y, mo - 1, d))
}

/// Milliseconds in a relative age token, using approximate month/year lengths —
/// close enough for "mail older than 3 months" and independent of the time zone.
fn relative_ms(v: &str) -> Option<f64> {
    let m = RELATIVE.captures(v)?;
    let n: f64 = m[1].parse().ok()?;
    let day = DAY_MS as f64;
    Some(match m[2].to_lowercase().as_str() {
        "d" => n * day,
        "m" => n * 30.0 * day,
        _ => n * 365.0 * day,
    })
}

/// Tokenize on spaces, but keep `op:"quoted value"` together.
pub fn tokenize(q: &str) -> Vec<&str> {
    TOKEN.find_iter(q).map(|m| m.as_str()).collect()
}

fn unquote(v: &str) -> &str {
    if v.starts_with('"') && v.ends_with('"') {
        if v.len() < 2 { "" } else { &v[1..v.len() - 1] }
    } else {
        v
    }
}

/// Parses `q`. `now` is epoch milliseconds (anchor for relative ages).
/// `self_addr` is the signed-in address, used to resolve Gmail's `me` in
/// from/to/cc — the local store matches addresses literally, so without it a
/// `from:me` search (what the "From me" chip inserts) would find nothing.
pub fn parse_query(q: &str, now: i64, self_addr: Option<&str>) -> ParsedQuery {
    let mut pq = ParsedQuery::default();
    let addr = |v: &str| -> String {
        match self_addr {
            Some(me) if !me.is_empty() && v.eq_ignore_ascii_case("me") => me.to_string(),
            _ => v.to_string(),
        }
    };
    for raw in tokenize(q.trim()) {
        // A bare OR (Gmail also accepts '|') makes the free-text terms alternatives.
        if raw == "OR" || raw == "|" {
            pq.any_text = true;
            continue;
        }
        if raw == "AND" {
            continue; // the default; accepted so a pasted query still works
        }

        let negated = raw.starts_with('-') && raw.len() > 1;
        let tok = if negated { &raw[1..] } else { raw };
        let colon = tok.find(':').filter(|&i| i > 0);
        let op = colon.map(|i| tok[..i].to_lowercase()).unwrap_or_default();
        let value = colon.map(|i| unquote(&tok[i + 1..])).unwrap_or("");

        if negated {
            // Only label negation can be inverted against the local store; every other
            // negated token is kept as an excluded text term rather than dropped.
            if op == "label" || op == "in" {
                pq.not_label = Some(value.to_string());
            } else {
                pq.not_text.push(unquote(tok).to_string());
            }
            continue;
        }

        match op.as_str() {
            "from" => pq.from = Some(addr(value)),
            "to" => pq.to = Some(addr(value)),
            "cc" => pq.cc = Some(addr(value)),
            "subject" => pq.subject = Some(value.to_string()),
            "label" => pq.label = Some(value.to_string()),
            "filename" => pq.filename = Some(value.to_string()),
            "category" => pq.label = Some(format!("CATEGORY_{}", value.to_uppercase())),
            "in" => match QueryScope::parse(value) {
                Some(s) => pq.scope = Some(s),
                None => pq.label = Some(value.to_string()), // in:<label> filters by label in Gmail too
            },
            "is" => match value.to_lowercase().as_str() {
                "unread" => pq.unread = Some(true),
                "read" => pq.unread = Some(false),
                "starred" => pq.starred = Some(true),
                "important" => pq.important = Some(true),
                "muted" => pq.muted = Some(true),
                _ => pq.text.push(tok.to_string()),
            },
            "has" => {
                if value.eq_ignore_ascii_case("attachment") {
                    pq.has_attachment = Some(true);
                } else {
                    pq.text.push(tok.to_string());
                }
            }
            "after" => match parse_date(value) {
                Some(d) => pq.after = Some(d),
                None => pq.text.push(tok.to_string()),
            },
            "before" => match parse_date(value) {
                Some(d) => pq.before = Some(d),
                None => pq.text.push(tok.to_string()),
            },
            "newer_than" => match relative_ms(value) {
                Some(ms) => pq.after = Some((now as f64 - ms) as i64),
                None => pq.text.push(tok.to_string()),
            },
            "older_than" => match relative_ms(value) {
                Some(ms) => pq.before = Some((now as f64 - ms) as i64),
                None => pq.text.push(tok.to_string()),
            },
            _ => pq.text.push(unquote(tok).to_string()),
        }
    }
    pq
}

/// Whether the query has anything the local store can evaluate.
pub fn has_local_terms(pq: &ParsedQuery) -> bool {
    !pq.text.is_empty()
        || !pq.not_text.is_empty()
        || pq.from.as_deref().is_some_and(|s| !s.is_empty())
        || pq.to.as_deref().is_some_and(|s| !s.is_empty())
        || pq.cc.as_deref().is_some_and(|s| !s.is_empty())
        || pq.subject.as_deref().is_some_and(|s| !s.is_empty())
        || pq.label.as_deref().is_some_and(|s| !s.is_empty())
        || pq.not_label.as_deref().is_some_and(|s| !s.is_empty())
        || pq.filename.as_deref().is_some_and(|s| !s.is_empty())
        || pq.unread.is_some()
        || pq.starred.is_some()
        || pq.important.is_some()
        || pq.muted.is_some()
        || pq.has_attachment.is_some()
        || pq.scope.is_some()
        || pq.after.is_some()
        || pq.before.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_785_369_600_000; // Date.UTC(2026, 6, 30)

    fn p(q: &str) -> ParsedQuery {
        parse_query(q, 0, None)
    }

    #[test]
    fn plain_words_become_text_terms() {
        let pq = p("quarterly numbers");
        assert_eq!(pq, ParsedQuery { text: vec!["quarterly".into(), "numbers".into()], ..Default::default() });
    }

    #[test]
    fn operators_are_extracted_quoted_values_keep_spaces() {
        let pq = p("from:bob@x.com subject:\"q3 report\" is:unread is:starred has:attachment label:Clients rest");
        assert_eq!(pq.from.as_deref(), Some("bob@x.com"));
        assert_eq!(pq.subject.as_deref(), Some("q3 report"));
        assert_eq!(pq.unread, Some(true));
        assert_eq!(pq.starred, Some(true));
        assert_eq!(pq.has_attachment, Some(true));
        assert_eq!(pq.label.as_deref(), Some("Clients"));
        assert_eq!(pq.text, vec!["rest"]);
    }

    #[test]
    fn is_and_has_values_case_fold() {
        assert_eq!(p("is:UNREAD").unread, Some(true));
    }

    #[test]
    fn before_after_parse_yyyy_mm_dd_to_epoch_ms() {
        let pq = p("after:2026/01/15 before:2026/02/01");
        assert_eq!(pq.after, Some(date_utc(2026, 0, 15)));
        assert_eq!(pq.before, Some(date_utc(2026, 1, 1)));
        assert_eq!(pq.after, Some(1_768_435_200_000));
    }

    #[test]
    fn unknown_operators_and_malformed_dates_fall_through_as_text() {
        assert_eq!(p("weird:thing after:soon").text, vec!["weird:thing", "after:soon"]);
    }

    #[test]
    fn cc_and_filename_are_extracted() {
        let pq = p("cc:ada@x.com filename:report.pdf");
        assert_eq!(pq.cc.as_deref(), Some("ada@x.com"));
        assert_eq!(pq.filename.as_deref(), Some("report.pdf"));
    }

    #[test]
    fn is_read_is_the_inverse_of_is_unread() {
        assert_eq!(p("is:read").unread, Some(false));
        assert!(p("is:read").text.is_empty());
        assert_eq!(p("is:unread").unread, Some(true));
    }

    #[test]
    fn is_important_and_is_muted_are_extracted() {
        assert_eq!(p("is:important").important, Some(true));
        assert_eq!(p("is:muted").muted, Some(true));
    }

    #[test]
    fn in_maps_known_scopes_and_treats_anything_else_as_a_label() {
        assert_eq!(p("in:spam").scope, Some(QueryScope::Spam));
        assert_eq!(p("in:anywhere").scope, Some(QueryScope::Anywhere));
        assert_eq!(p("in:Clients").label.as_deref(), Some("Clients"));
        assert_eq!(p("in:Clients").scope, None);
    }

    #[test]
    fn category_maps_onto_the_category_label() {
        assert_eq!(p("category:promotions").label.as_deref(), Some("CATEGORY_PROMOTIONS"));
    }

    #[test]
    fn newer_than_older_than_resolve_against_the_supplied_now() {
        assert_eq!(parse_query("newer_than:7d", NOW, None).after, Some(NOW - 7 * DAY_MS));
        assert_eq!(parse_query("older_than:1y", NOW, None).before, Some(NOW - 365 * DAY_MS));
        assert_eq!(parse_query("older_than:3m", NOW, None).before, Some(NOW - 90 * DAY_MS));
    }

    #[test]
    fn malformed_relative_ages_fall_through_as_text() {
        assert_eq!(parse_query("newer_than:soon", NOW, None).text, vec!["newer_than:soon"]);
    }

    #[test]
    fn after_before_also_accept_iso_dashes() {
        assert_eq!(p("after:2026-01-15").after, Some(date_utc(2026, 0, 15)));
    }

    #[test]
    fn a_leading_dash_excludes_a_text_term() {
        let pq = p("invoice -draft");
        assert_eq!(pq.text, vec!["invoice"]);
        assert_eq!(pq.not_text, vec!["draft"]);
    }

    #[test]
    fn a_negated_label_becomes_not_label() {
        assert_eq!(p("-label:Clients").not_label.as_deref(), Some("Clients"));
        assert_eq!(p("-in:Clients").not_label.as_deref(), Some("Clients"));
    }

    #[test]
    fn a_negated_operator_we_cannot_invert_is_kept_as_an_excluded_term() {
        assert_eq!(p("-from:bob@x.com").not_text, vec!["from:bob@x.com"]);
    }

    #[test]
    fn bare_or_marks_the_text_terms_as_alternatives() {
        let pq = p("invoice OR quote");
        assert_eq!(pq.text, vec!["invoice", "quote"]);
        assert!(pq.any_text);
    }

    #[test]
    fn a_bare_and_is_accepted_and_changes_nothing() {
        let pq = p("invoice AND quote");
        assert_eq!(pq.text, vec!["invoice", "quote"]);
        assert!(!pq.any_text);
    }

    #[test]
    fn a_lone_dash_stays_a_text_term() {
        assert_eq!(p("-").text, vec!["-"]);
    }

    #[test]
    fn me_resolves_to_the_signed_in_address() {
        let pq = parse_query("from:me to:ME cc:me", 0, Some("ada@x.com"));
        assert_eq!(pq.from.as_deref(), Some("ada@x.com"));
        assert_eq!(pq.to.as_deref(), Some("ada@x.com"));
        assert_eq!(pq.cc.as_deref(), Some("ada@x.com"));
    }

    #[test]
    fn me_is_left_alone_when_no_signed_in_address_is_given() {
        assert_eq!(p("from:me").from.as_deref(), Some("me"));
    }

    #[test]
    fn date_utc_matches_js_semantics() {
        assert_eq!(date_utc(1970, 0, 1), 0);
        assert_eq!(date_utc(2026, 6, 30), NOW);
        assert_eq!(date_utc(2026, 12, 1), date_utc(2027, 0, 1));
    }

    #[test]
    fn has_local_terms_detects_anything_evaluable() {
        assert!(!has_local_terms(&p("")));
        assert!(has_local_terms(&p("hello")));
        assert!(has_local_terms(&p("is:read")));
        assert!(has_local_terms(&p("in:anywhere")));
    }
}
