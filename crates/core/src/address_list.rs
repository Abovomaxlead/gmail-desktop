//! RFC 5322-lite address-list parser. Unlike `address::split_addresses`, this
//! respects quoted display names that contain commas (`"Doe, John" <j@d>`) so a
//! header string can be split into individual `{ name, email }` entries.
//! Anything that doesn't yield a syntactically valid email is dropped, so
//! garbage input parses to an empty list.

use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedAddress {
    pub name: Option<String>,
    pub email: String,
}

static EMAIL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[^\s@]+@[^\s@]+\.[^\s@]+$").expect("email regex"));
static ANGLE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<([^>]*)>").expect("angle regex"));

/// Split on commas that are NOT inside a double-quoted display name.
fn split_entries(header: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_quotes = false;
    for (i, ch) in header.char_indices() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch == ',' && !in_quotes {
            out.push(&header[start..i]);
            start = i + 1;
        }
    }
    out.push(&header[start..]);
    out
}

fn strip_outer_quotes(s: &str) -> &str {
    let s = s.strip_prefix('"').unwrap_or(s);
    s.strip_suffix('"').unwrap_or(s)
}

fn parse_entry(raw: &str) -> Option<ParsedAddress> {
    let entry = raw.trim();
    if entry.is_empty() {
        return None;
    }

    if let Some(angle) = ANGLE_RE.captures(entry) {
        let email = angle[1].trim();
        if !EMAIL_RE.is_match(email) {
            return None;
        }
        let at = angle.get(0).map_or(0, |m| m.start());
        let name = strip_outer_quotes(entry[..at].trim()).trim();
        return Some(ParsedAddress {
            name: (!name.is_empty()).then(|| name.to_string()),
            email: email.to_string(),
        });
    }

    let bare = strip_outer_quotes(entry).trim();
    EMAIL_RE
        .is_match(bare)
        .then(|| ParsedAddress { name: None, email: bare.to_string() })
}

pub fn parse_address_list(header: &str) -> Vec<ParsedAddress> {
    if header.is_empty() {
        return Vec::new();
    }
    split_entries(header).into_iter().filter_map(parse_entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pa(name: Option<&str>, email: &str) -> ParsedAddress {
        ParsedAddress { name: name.map(str::to_string), email: email.to_string() }
    }

    #[test]
    fn empty_and_whitespace() {
        assert!(parse_address_list("").is_empty());
        assert!(parse_address_list("   ").is_empty());
    }

    #[test]
    fn bare_email() {
        assert_eq!(parse_address_list("a@b.com"), vec![pa(None, "a@b.com")]);
    }

    #[test]
    fn name_and_angle_bracket_email() {
        assert_eq!(parse_address_list("John Doe <john@doe.com>"), vec![pa(Some("John Doe"), "john@doe.com")]);
    }

    #[test]
    fn quoted_name_with_comma() {
        assert_eq!(parse_address_list("\"Doe, John\" <j@d.com>"), vec![pa(Some("Doe, John"), "j@d.com")]);
    }

    #[test]
    fn multiple_comma_separated_entries() {
        assert_eq!(
            parse_address_list("Ann <ann@x.com>, bob@x.com, \"Carr, Zoe\" <zoe@x.com>"),
            vec![pa(Some("Ann"), "ann@x.com"), pa(None, "bob@x.com"), pa(Some("Carr, Zoe"), "zoe@x.com")]
        );
    }

    #[test]
    fn angle_brackets_with_empty_name() {
        assert_eq!(parse_address_list("<solo@x.com>"), vec![pa(None, "solo@x.com")]);
    }

    #[test]
    fn garbage_entries_are_dropped() {
        assert!(parse_address_list("hello world, not-an-email, , ,").is_empty());
    }

    #[test]
    fn garbage_mixed_with_valid() {
        assert_eq!(
            parse_address_list("garbage, Real Person <real@x.com>"),
            vec![pa(Some("Real Person"), "real@x.com")]
        );
    }

    #[test]
    fn trims_surrounding_whitespace() {
        assert_eq!(parse_address_list("   spaced@x.com   "), vec![pa(None, "spaced@x.com")]);
    }

    #[test]
    fn unquoted_name_preserved() {
        assert_eq!(
            parse_address_list("Marketing Team <team@corp.com>"),
            vec![pa(Some("Marketing Team"), "team@corp.com")]
        );
    }
}
