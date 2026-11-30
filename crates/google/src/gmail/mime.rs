//! Builds outgoing RFC 2822 MIME messages from a `ComposePayload` for sending
//! via the Gmail API. Assembles multipart/alternative (plain text + HTML)
//! bodies, optionally nested in multipart/mixed with base64-encoded
//! attachments, with header encoding/sanitisation; also base64url-encodes the
//! final MIME for the Gmail `raw` message field.

use std::sync::LazyLock;

use gn_core::ComposePayload;
use gn_core::address::format_address;
use regex::Regex;

use crate::b64::{decode_lenient, encode_base64, encode_base64url};

const CRLF: &str = "\r\n";
// Fixed boundaries are safe: every body part is base64-encoded, so the
// boundary string cannot occur inside part content.
const ALT: &str = "gmn-alt-0000000000";
const MIX: &str = "gmn-mix-0000000000";

static FROM_WITH_ANGLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*?)<([^<>]+)>\s*$").unwrap());
static MIME_TYPE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_.+-]+/[A-Za-z0-9_.+-]+$").unwrap());

fn base64_lines(bytes: &[u8]) -> String {
    let b64 = encode_base64(bytes);
    // base64 output is ASCII, so byte-wise chunking is char-safe.
    b64.as_bytes()
        .chunks(76)
        .map(|c| std::str::from_utf8(c).unwrap_or_default())
        .collect::<Vec<_>>()
        .join(CRLF)
}

fn encode_header_value(value: &str) -> String {
    if value.chars().all(|c| ('\x20'..='\x7e').contains(&c)) {
        return value.to_owned();
    }
    format!("=?UTF-8?B?{}?=", encode_base64(value.as_bytes()))
}

/// Replace every run of CR / LF / NUL with one space and trim, so a value can
/// never start a new header line.
fn header_safe(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut in_run = false;
    for c in value.chars() {
        if matches!(c, '\r' | '\n' | '\0') {
            if !in_run {
                out.push(' ');
            }
            in_run = true;
        } else {
            out.push(c);
            in_run = false;
        }
    }
    out.trim().to_owned()
}

/// Render a From value as a valid header. Send-as aliases carry a display name,
/// so `from` may arrive as `Name <a@b>`; a raw copy would emit an unencoded 8-bit
/// name for anything non-ASCII. Split the name off, RFC 2047-encode it when it is
/// non-ASCII (an encoded word must NOT be quoted), and otherwise quote it only
/// when it contains a character that would break the address parse.
fn from_header(from: &str) -> String {
    let safe = header_safe(from);
    let Some(m) = FROM_WITH_ANGLE.captures(&safe) else { return safe };
    let email = m[2].trim();
    let raw_name = m[1].trim();
    let name = raw_name
        .strip_prefix('"')
        .and_then(|n| n.strip_suffix('"'))
        .unwrap_or(raw_name);
    if name.is_empty() {
        return email.to_owned();
    }
    let encoded = encode_header_value(name);
    if encoded != name {
        return format!("{encoded} <{email}>");
    }
    format_address(Some(name), email)
}

fn safe_filename(name: &str) -> String {
    let cleaned = header_safe(name).replace(['"', '\\'], "_");
    if cleaned.is_empty() { "attachment".to_owned() } else { cleaned }
}

fn safe_mime_type(t: &str) -> &str {
    if MIME_TYPE.is_match(t) { t } else { "application/octet-stream" }
}

fn text_part(mime_type: &str, content: &str) -> String {
    [
        format!("Content-Type: {mime_type}; charset=UTF-8"),
        "Content-Transfer-Encoding: base64".to_owned(),
        String::new(),
        base64_lines(content.as_bytes()),
    ]
    .join(CRLF)
}

pub fn build_mime(p: &ComposePayload) -> String {
    let join_safe = |list: &[String]| list.iter().map(|a| header_safe(a)).collect::<Vec<_>>().join(", ");
    let mut headers = vec![format!("From: {}", from_header(&p.from)), format!("To: {}", join_safe(&p.to))];
    if !p.cc.is_empty() {
        headers.push(format!("Cc: {}", join_safe(&p.cc)));
    }
    if !p.bcc.is_empty() {
        headers.push(format!("Bcc: {}", join_safe(&p.bcc)));
    }
    headers.push(format!("Subject: {}", encode_header_value(&header_safe(&p.subject))));
    if let Some(r) = p.in_reply_to.as_deref().filter(|r| !r.is_empty()) {
        headers.push(format!("In-Reply-To: {}", header_safe(r)));
    }
    if let Some(r) = p.references.as_deref().filter(|r| !r.is_empty()) {
        headers.push(format!("References: {}", header_safe(r)));
    }
    headers.push("MIME-Version: 1.0".to_owned());

    let alternative = [
        format!("--{ALT}"),
        text_part("text/plain", &p.text),
        format!("--{ALT}"),
        text_part("text/html", &p.html),
        format!("--{ALT}--"),
    ]
    .join(CRLF);

    if p.attachments.is_empty() {
        headers.push(format!("Content-Type: multipart/alternative; boundary=\"{ALT}\""));
        headers.push(String::new());
        headers.push(alternative);
        return headers.join(CRLF);
    }

    let attachment_parts = p.attachments.iter().map(|a| {
        let filename = safe_filename(&a.filename);
        [
            format!("--{MIX}"),
            format!("Content-Type: {}; name=\"{filename}\"", safe_mime_type(&a.mime_type)),
            "Content-Transfer-Encoding: base64".to_owned(),
            format!("Content-Disposition: attachment; filename=\"{filename}\""),
            String::new(),
            base64_lines(&decode_lenient(&a.content_base64)),
        ]
        .join(CRLF)
    });

    headers.push(format!("Content-Type: multipart/mixed; boundary=\"{MIX}\""));
    headers.push(String::new());
    headers.push(format!("--{MIX}"));
    headers.push(format!("Content-Type: multipart/alternative; boundary=\"{ALT}\""));
    headers.push(String::new());
    headers.push(alternative);
    headers.extend(attachment_parts);
    headers.push(format!("--{MIX}--"));
    headers.join(CRLF)
}

/// The MIME text as the base64url string Gmail's `raw` field expects.
pub fn to_raw_base64url(mime: &str) -> String {
    encode_base64url(mime.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::b64::decode_base64url_string;
    use gn_core::ComposeAttachment;

    fn base() -> ComposePayload {
        ComposePayload {
            from: "me@example.com".into(),
            to: vec!["a@x.com".into(), "b@x.com".into()],
            cc: vec![],
            bcc: vec![],
            subject: "Hello world".into(),
            text: "plain body".into(),
            html: "<p>html body</p>".into(),
            attachments: vec![],
            thread_id: None,
            in_reply_to: None,
            references: None,
            draft_id: None,
            label_ids: None,
        }
    }

    fn b64(s: &str) -> String {
        encode_base64(s.as_bytes())
    }

    #[test]
    fn a_simple_message_is_multipart_alternative_with_both_bodies() {
        let mime = build_mime(&base());
        assert!(mime.contains("From: me@example.com\r\n"));
        assert!(mime.contains("To: a@x.com, b@x.com\r\n"));
        assert!(mime.contains("Subject: Hello world\r\n"));
        assert!(mime.contains("MIME-Version: 1.0\r\n"));
        assert!(mime.contains("Content-Type: multipart/alternative"));
        assert!(!mime.contains("Cc:"));
        assert!(!mime.contains("Bcc:"));
        assert!(mime.contains("Content-Type: text/plain; charset=UTF-8"));
        assert!(mime.contains("Content-Type: text/html; charset=UTF-8"));
        assert!(mime.contains(&b64("plain body")));
        assert!(mime.contains(&b64("<p>html body</p>")));
        // exactly one blank line separates headers from body
        assert!(mime.split("\r\n\r\n").next().unwrap().contains("MIME-Version: 1.0"));
    }

    #[test]
    fn cc_and_reply_headers_appear_when_set() {
        let mime = build_mime(&ComposePayload {
            cc: vec!["c@x.com".into()],
            bcc: vec!["d@x.com".into()],
            in_reply_to: Some("<msg-1@example.com>".into()),
            references: Some("<msg-0@example.com> <msg-1@example.com>".into()),
            ..base()
        });
        assert!(mime.contains("Cc: c@x.com\r\n"));
        assert!(mime.contains("Bcc: d@x.com\r\n"));
        assert!(mime.contains("In-Reply-To: <msg-1@example.com>\r\n"));
        assert!(mime.contains("References: <msg-0@example.com> <msg-1@example.com>\r\n"));
    }

    #[test]
    fn non_ascii_subjects_are_rfc2047_encoded() {
        let mime = build_mime(&ComposePayload { subject: "Héllo ✓".into(), ..base() });
        assert!(mime.contains(&format!("Subject: =?UTF-8?B?{}?=\r\n", b64("Héllo ✓"))));
    }

    #[test]
    fn attachments_switch_the_message_to_multipart_mixed() {
        let pdf = b64("fake-pdf-bytes");
        let mime = build_mime(&ComposePayload {
            attachments: vec![ComposeAttachment {
                filename: "q3.pdf".into(),
                mime_type: "application/pdf".into(),
                content_base64: pdf.clone(),
            }],
            ..base()
        });
        assert!(mime.contains("Content-Type: multipart/mixed"));
        assert!(mime.contains("Content-Type: multipart/alternative"));
        assert!(mime.contains("Content-Type: application/pdf; name=\"q3.pdf\""));
        assert!(mime.contains("Content-Disposition: attachment; filename=\"q3.pdf\""));
        assert!(mime.contains(&pdf));
        // mixed wrapper must close after the attachment
        assert!(mime.trim_end().ends_with("--"));
    }

    #[test]
    fn raw_base64url_is_urlsafe_and_decodes_back() {
        let mime = build_mime(&base());
        let raw = to_raw_base64url(&mime);
        assert!(raw.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        assert_eq!(decode_base64url_string(&raw), mime);
    }

    #[test]
    fn long_bodies_are_wrapped_to_76_char_base64_lines() {
        let mime = build_mime(&ComposePayload { text: "x".repeat(5000), ..base() });
        let body = mime.split("\r\n\r\n").skip(1).collect::<Vec<_>>().join("\r\n\r\n");
        for line in body.split("\r\n") {
            assert!(line.len() <= 76, "{} chars: {line}", line.len());
        }
    }

    #[test]
    fn crlf_in_header_bound_values_cannot_forge_extra_headers() {
        let mime = build_mime(&ComposePayload {
            to: vec!["a@x.com\r\nBcc: evil@x.com".into()],
            in_reply_to: Some("<msg-1@example.com>\r\nX-Injected: 1".into()),
            ..base()
        });
        assert!(!mime.to_lowercase().contains("\r\nbcc:"));
        assert!(!mime.to_lowercase().contains("\r\nx-injected:"));
        assert!(mime.contains("To: a@x.com Bcc: evil@x.com\r\n"));
    }

    #[test]
    fn hostile_attachment_metadata_is_neutralized() {
        let mime = build_mime(&ComposePayload {
            attachments: vec![ComposeAttachment {
                filename: "a\"; name=\"b\r\nX-Evil: 1".into(),
                mime_type: "application/pdf\r\nX-Evil: 1".into(),
                content_base64: b64("x"),
            }],
            ..base()
        });
        assert!(!mime.to_lowercase().contains("\r\nx-evil:"));
        assert!(mime.contains("Content-Type: application/octet-stream; name=\"a_; name=_b X-Evil: 1\""));
    }

    fn from(f: &str) -> String {
        build_mime(&ComposePayload { from: f.into(), ..base() })
    }

    #[test]
    fn from_keeps_a_bare_alias_address_untouched() {
        assert!(from("info@corp.com").contains("From: info@corp.com\r\n"));
    }

    #[test]
    fn from_renders_a_send_as_display_name() {
        assert!(from("Info Desk <info@corp.com>").contains("From: Info Desk <info@corp.com>\r\n"));
    }

    #[test]
    fn from_quotes_a_display_name_containing_a_comma() {
        assert!(from("Corp, Info <info@corp.com>").contains("From: \"Corp, Info\" <info@corp.com>\r\n"));
    }

    #[test]
    fn from_rfc2047_encodes_a_non_ascii_display_name_instead_of_quoting_it() {
        let out = from("Bäckerei Müller <info@corp.com>");
        assert!(out.contains(&format!("From: =?UTF-8?B?{}?= <info@corp.com>", b64("Bäckerei Müller"))));
    }

    #[test]
    fn from_strips_a_header_injection_attempt_in_the_alias() {
        let out = from("Evil\r\nBcc: leak@x.com <info@corp.com>");
        assert!(!out.contains("\r\nBcc: leak@x.com"));
        assert!(out.contains("info@corp.com"));
    }

    #[test]
    fn from_drops_an_empty_display_name() {
        assert!(from("\"\" <info@corp.com>").contains("From: info@corp.com\r\n"));
    }
}
