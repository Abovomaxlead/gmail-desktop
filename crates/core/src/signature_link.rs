//! Validates and normalises a URL typed into the signature editor's link
//! prompt. Only http/https are allowed (a bare host is assumed https); unsafe
//! schemes like javascript:/data:/mailto: are rejected so the toolbar can never
//! inject an active/unsafe href. Returns the WHATWG-normalised href.

use std::sync::LazyLock;

use regex::Regex;
use url::Url;

static SCHEME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^[a-z][a-z0-9+.-]*:").unwrap());

/// The normalised href, or `None` when the input can't be a safe link.
pub fn validate_signature_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if SCHEME.is_match(trimmed) { trimmed.to_string() } else { format!("https://{trimmed}") };
    let url = Url::parse(&candidate).ok()?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return None;
    }
    Some(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cases() {
        let cases: [(&str, Option<&str>); 12] = [
            ("https://example.com", Some("https://example.com/")),
            ("http://example.com/path?q=1", Some("http://example.com/path?q=1")),
            ("HTTPS://Example.com", Some("https://example.com/")),
            ("example.com", Some("https://example.com/")),
            ("sub.example.com/foo", Some("https://sub.example.com/foo")),
            ("  https://example.com/  ", Some("https://example.com/")),
            ("javascript:alert(1)", None),
            ("mailto:foo@bar.com", None),
            ("ftp://files.example.com", None),
            ("data:text/html,<b>x</b>", None),
            ("", None),
            ("   ", None),
        ];
        for (input, expected) in cases {
            assert_eq!(validate_signature_url(input).as_deref(), expected, "{input:?}");
        }
    }
}
