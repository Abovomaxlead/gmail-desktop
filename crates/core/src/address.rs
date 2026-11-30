//! Minimal RFC 5322 address helpers: extract a display name from an
//! `"Name" <addr>`-style string, extract/normalize the bare lowercase email,
//! build a `Name <addr>` form and split a comma-separated address string into
//! trimmed parts. Good enough for display and reply prefill.
//!
//! Known v1 limit: [`split_addresses`] breaks on quoted names containing
//! commas; `address_list::parse_address_list` handles that case.

use std::sync::LazyLock;

use regex::Regex;

static DISPLAY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^\s*"?([^"<]*?)"?\s*<.*>\s*$"#).expect("display name regex"));
static ANGLE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<([^>]+)>").expect("angle regex"));
static NEEDS_QUOTES_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"[",<>:;@\\]"#).expect("needs-quotes regex"));

/// The display name of `"Name" <addr>`, falling back to the address itself.
pub fn display_name(addr: &str) -> String {
    let name = DISPLAY_RE
        .captures(addr)
        .and_then(|m| m.get(1))
        .map(|m| m.as_str().trim())
        .unwrap_or("");
    if name.is_empty() {
        addr.replace(['<', '>'], "").trim().to_string()
    } else {
        name.to_string()
    }
}

/// The bare, trimmed, lowercased email of an address string.
pub fn email_of(addr: &str) -> String {
    let inner = ANGLE_RE
        .captures(addr)
        .and_then(|m| m.get(1))
        .map_or(addr, |m| m.as_str());
    inner.trim().to_lowercase()
}

/// Build a header/display form from a name + address pair: `Name <a@b>`, with
/// the name quoted when it carries a character that would otherwise break the
/// address parse (a comma, a quote, or an angle bracket). Returns the bare
/// address when there is no name. Callers that write this into a real mail
/// header are responsible for RFC 2047 encoding a non-ASCII name.
pub fn format_address(name: Option<&str>, email: &str) -> String {
    let name = name.unwrap_or("").trim();
    if name.is_empty() {
        return email.to_string();
    }
    let inner = if NEEDS_QUOTES_RE.is_match(name) {
        let mut q = String::with_capacity(name.len() + 2);
        q.push('"');
        for c in name.chars() {
            if c == '\\' || c == '"' {
                q.push('\\');
            }
            q.push(c);
        }
        q.push('"');
        q
    } else {
        name.to_string()
    };
    format!("{inner} <{email}>")
}

/// Split on every comma, trim each part and drop empties.
pub fn split_addresses(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_prefers_the_name_part() {
        assert_eq!(display_name("\"Ada Lovelace\" <ada@example.com>"), "Ada Lovelace");
        assert_eq!(display_name("Ada Lovelace <ada@example.com>"), "Ada Lovelace");
        assert_eq!(display_name("ada@example.com"), "ada@example.com");
    }

    #[test]
    fn email_of_extracts_and_lowercases_the_address() {
        assert_eq!(email_of("\"Ada\" <ADA@Example.com>"), "ada@example.com");
        assert_eq!(email_of("ada@example.com"), "ada@example.com");
    }

    #[test]
    fn split_addresses_splits_a_comma_separated_header() {
        assert_eq!(
            split_addresses("a@x.com, \"B\" <b@x.com>,c@x.com"),
            vec!["a@x.com", "\"B\" <b@x.com>", "c@x.com"]
        );
        assert!(split_addresses("").is_empty());
    }

    #[test]
    fn format_address_builds_a_display_name_form() {
        assert_eq!(format_address(Some("Ada Lovelace"), "ada@example.com"), "Ada Lovelace <ada@example.com>");
        assert_eq!(format_address(None, "ada@example.com"), "ada@example.com");
        assert_eq!(format_address(Some("   "), "ada@example.com"), "ada@example.com");
    }

    #[test]
    fn format_address_quotes_a_name_that_would_break_the_address_parse() {
        assert_eq!(
            format_address(Some("Lovelace, Ada"), "ada@example.com"),
            "\"Lovelace, Ada\" <ada@example.com>"
        );
        assert_eq!(
            format_address(Some("Ada \"Countess\""), "ada@example.com"),
            "\"Ada \\\"Countess\\\"\" <ada@example.com>"
        );
    }
}
