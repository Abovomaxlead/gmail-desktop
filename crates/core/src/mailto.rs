//! Parser for `mailto:` links (RFC 6068 basics only):
//! `mailto:addr[,addr...][?subject=&body=&cc=]`. Percent-decoding applies to
//! every component; unlike application/x-www-form-urlencoded, '+' is a literal
//! character here, NOT a space.

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MailtoResult {
    pub to: String,
    pub subject: Option<String>,
    pub body: Option<String>,
    pub cc: Option<String>,
}

/// `decodeURIComponent` that returns its input unchanged when it is malformed
/// (bad escape or invalid UTF-8) instead of failing.
fn decode_component(s: &str) -> String {
    fn hex(b: u8) -> Option<u8> {
        (b as char).to_digit(16).map(|d| d as u8)
    }
    if !s.contains('%') {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let decoded = match (bytes.get(i + 1).copied().and_then(hex), bytes.get(i + 2).copied().and_then(hex)) {
                (Some(h), Some(l)) => h * 16 + l,
                _ => return s.to_string(),
            };
            out.push(decoded);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

pub fn parse_mailto(url: &str) -> Option<MailtoResult> {
    let rest = url.strip_prefix("mailto:")?;
    let (addr_part, query) = match rest.split_once('?') {
        Some((a, q)) => (a, q),
        None => (rest, ""),
    };

    let to = addr_part
        .split(',')
        .map(|a| decode_component(a.trim()))
        .filter(|a| !a.is_empty())
        .collect::<Vec<_>>()
        .join(", ");

    let mut result = MailtoResult { to, ..MailtoResult::default() };
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, raw_value) = pair.split_once('=').unwrap_or((pair, ""));
        let value = decode_component(raw_value);
        match key {
            "subject" => result.subject = Some(value),
            "body" => result.body = Some(value),
            "cc" => result.cc = Some(value),
            _ => {}
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(to: &str, subject: Option<&str>, body: Option<&str>, cc: Option<&str>) -> Option<MailtoResult> {
        Some(MailtoResult {
            to: to.into(),
            subject: subject.map(Into::into),
            body: body.map(Into::into),
            cc: cc.map(Into::into),
        })
    }

    #[test]
    fn table() {
        let cases: Vec<(&str, &str, Option<MailtoResult>)> = vec![
            ("plain address, no query", "mailto:bob@example.com", r("bob@example.com", None, None, None)),
            (
                "full params",
                "mailto:bob@example.com?subject=Hi&body=Hello&cc=carol@example.com",
                r("bob@example.com", Some("Hi"), Some("Hello"), Some("carol@example.com")),
            ),
            (
                "percent-decoding, plus stays literal",
                "mailto:bob@example.com?subject=Hi%20There&body=Line1%0ALine2+more",
                r("bob@example.com", Some("Hi There"), Some("Line1\nLine2+more"), None),
            ),
            ("empty address still parses query", "mailto:?subject=Hello&body=Hi", r("", Some("Hello"), Some("Hi"), None)),
            (
                "multiple addresses comma-joined",
                "mailto:bob@example.com,carol@example.com?subject=Team",
                r("bob@example.com, carol@example.com", Some("Team"), None, None),
            ),
            ("not a mailto url", "https://example.com", None),
            ("empty string", "", None),
        ];
        for (name, url, expected) in cases {
            assert_eq!(parse_mailto(url), expected, "{name}");
        }
    }

    #[test]
    fn malformed_escapes_are_kept_verbatim() {
        assert_eq!(parse_mailto("mailto:a@b.c?subject=100%").unwrap().subject.as_deref(), Some("100%"));
        assert_eq!(parse_mailto("mailto:a@b.c?subject=%zz").unwrap().subject.as_deref(), Some("%zz"));
        assert_eq!(parse_mailto("mailto:a@b.c?subject=%FF").unwrap().subject.as_deref(), Some("%FF"));
        assert_eq!(parse_mailto("mailto:a@b.c?subject=%C3%A9").unwrap().subject.as_deref(), Some("é"));
    }
}
