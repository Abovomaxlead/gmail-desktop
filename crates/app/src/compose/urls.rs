//! Normalises and guards user-entered web addresses (insert link, insert photo, Drive links). Port of
//! `shared/urls.ts`: strips C0 control characters that can hide a scheme (`java\tscript:`), allows only
//! `http`/`https`, prepends `https://` to a bare host and treats a colon followed by digits
//! (`localhost:3000`) as a port rather than a scheme.

/// The normalised address, or `None` when it cannot be a safe web link.
pub fn normalize_web_url(raw: &str) -> Option<String> {
    let cleaned: String = raw.chars().filter(|c| !matches!(*c, '\u{0}'..='\u{1f}' | '\u{7f}')).collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        return None;
    }
    let Some(colon) = scheme_end(cleaned) else { return Some(format!("https://{cleaned}")) };
    let scheme = &cleaned[..colon];
    let after = &cleaned[colon + 1..];
    let has_slashes = after.starts_with("//");
    // "host:8080/path" is not a scheme: a colon followed by digits is a port.
    if !has_slashes {
        let digits = after.chars().take_while(char::is_ascii_digit).count();
        if digits > 0 && after[digits..].chars().next().is_none_or(|c| matches!(c, '/' | '?' | '#')) {
            return Some(format!("https://{cleaned}"));
        }
    }
    (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")).then(|| cleaned.to_string())
}

/// Index of the colon ending a leading `scheme:` (`[a-z][a-z0-9+.-]*`).
fn scheme_end(s: &str) -> Option<usize> {
    let mut chars = s.char_indices();
    let (_, first) = chars.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    for (i, c) in chars {
        if c == ':' {
            return Some(i);
        }
        if !(c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-')) {
            return None;
        }
    }
    None
}

/// A link target for the insert-link popover: `mailto:` is allowed besides web addresses.
pub fn normalize_link_target(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() >= 7 && trimmed[..7].eq_ignore_ascii_case("mailto:") {
        return Some(trimmed.to_string());
    }
    normalize_web_url(trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_hosts_get_https() {
        assert_eq!(normalize_web_url("example.com").as_deref(), Some("https://example.com"));
        assert_eq!(normalize_web_url("  example.com/a b ").as_deref(), Some("https://example.com/a b"));
        assert_eq!(normalize_web_url("localhost:3000/x").as_deref(), Some("https://localhost:3000/x"));
        assert_eq!(normalize_web_url("host:8080").as_deref(), Some("https://host:8080"));
    }

    #[test]
    fn only_http_schemes_pass() {
        assert_eq!(normalize_web_url("http://a.example").as_deref(), Some("http://a.example"));
        assert_eq!(normalize_web_url("HTTPS://a.example").as_deref(), Some("HTTPS://a.example"));
        assert!(normalize_web_url("javascript:alert(1)").is_none());
        assert!(normalize_web_url("java\tscript:alert(1)").is_none());
        assert!(normalize_web_url("data:text/html,x").is_none());
        assert!(normalize_web_url("file:///etc/passwd").is_none());
        assert!(normalize_web_url("   ").is_none());
    }

    #[test]
    fn mailto_is_a_link_target_only() {
        assert_eq!(normalize_link_target("mailto:a@b.c").as_deref(), Some("mailto:a@b.c"));
        assert!(normalize_web_url("mailto:a@b.c").is_none());
        assert_eq!(normalize_link_target("b.c").as_deref(), Some("https://b.c"));
    }
}
