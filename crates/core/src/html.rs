//! HTML sanitizer that strips markup which can navigate or re-target the
//! message view and neutralises active/dangerous markup before HTML is
//! rendered. Used by the message reader (incoming mail), the signature editor
//! and the print document. A pragmatic tag-level regex pass, not a full HTML
//! parser; it only ever TIGHTENS: scripts, inline event handlers, unsafe `src`
//! schemes and `<meta>`/`<base>` are removed.

use std::sync::LazyLock;

use regex::{Captures, Regex};

static SCHEME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^([a-z][a-z0-9+.-]*):").unwrap());
static SCRIPT_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<\s*script\b[^>]*>.*?<\s*/\s*script\s*>").unwrap());
static SCRIPT_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<\s*/?\s*script\b[^>]*>").unwrap());
static EVENT_HANDLER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\s+on[A-Za-z0-9_]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)"#).unwrap());
static SRC_ATTR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\s+src\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#).unwrap());
static META_BASE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<\s*/?\s*(?:meta|base)\b[^>]*>").unwrap());

/// Only these schemes are allowed on a `src`. https and data:image/* cover both
/// remote and inline (data-URI) signature images; a schemeless value (relative
/// path or protocol-relative //host) has no active scheme and is left as-is.
/// Everything else (javascript:, data:text/html, vbscript:, file:, cid:, …) is
/// dropped.
fn is_safe_src(raw_value: &str) -> bool {
    let value = raw_value.trim();
    let Some(scheme) = SCHEME.captures(value) else {
        return true; // relative or protocol-relative — no active scheme
    };
    match scheme[1].to_ascii_lowercase().as_str() {
        "https" => true,
        // http images in RECEIVED mail stay behind the per-sender image
        // allowance; keep them renderable.
        "http" => true,
        "data" => value.get(..11).is_some_and(|p| p.eq_ignore_ascii_case("data:image/")),
        _ => false,
    }
}

pub fn strip_active_markup(html: &str) -> String {
    // <script>…</script> (and any stray/self-closing script tag), removed
    // outright as defence in depth.
    let s = SCRIPT_BLOCK.replace_all(html, "");
    let s = SCRIPT_TAG.replace_all(&s, "");
    // Inline event handlers (onerror, onclick, onload, …). Requires the
    // attribute to be whitespace-delimited so lookalikes inside quoted
    // URLs/text (e.g. "?onx=1") are not corrupted.
    let s = EVENT_HANDLER.replace_all(&s, "");
    // Drop a `src` attribute whose scheme isn't allowed, keeping the element.
    let s = SRC_ATTR.replace_all(&s, |c: &Captures| {
        let value = c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)).map_or("", |m| m.as_str());
        if is_safe_src(value) { c[0].to_string() } else { String::new() }
    });
    // <meta>/<base> can refresh-navigate or re-target the frame. Void
    // elements, so a tag-level regex is reliable.
    META_BASE.replace_all(&s, "").into_owned()
}

/// Decodes the character references Gmail leaves in plain-text fields such as thread snippets
/// (`&#39;`, `&quot;`, `&amp;`, `&lt;`, `&gt;`, `&nbsp;`, numeric `&#NNN;`/`&#xHH;`). Unknown
/// references are kept verbatim.
pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let tail = &rest[amp..];
        let decoded = tail.find(';').filter(|&end| end <= 10).and_then(|end| {
            let name = &tail[1..end];
            let ch = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ => name
                    .strip_prefix("#x")
                    .or_else(|| name.strip_prefix("#X"))
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                    .and_then(char::from_u32),
            };
            ch.map(|c| (c, end))
        });
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_entities_handles_named_numeric_and_unknown() {
        assert_eq!(decode_entities("collega&#39;s &amp; &quot;x&quot; &#x263A;"), "collega's & \"x\" \u{263a}");
        assert_eq!(decode_entities("a &bogus; b & c &#;"), "a &bogus; b & c &#;");
    }

    #[test]
    fn removes_meta_refresh_regardless_of_case_and_spacing() {
        let html = "<p>hi</p><META HTTP-EQUIV=\"refresh\" content=\"0;url=https://evil.example/\">< meta http-equiv=refresh >";
        assert_eq!(strip_active_markup(html), "<p>hi</p>");
    }

    #[test]
    fn removes_base_tags() {
        assert_eq!(
            strip_active_markup("<base href=\"https://evil.example/\"><a href=\"/x\">x</a>"),
            "<a href=\"/x\">x</a>"
        );
    }

    #[test]
    fn leaves_normal_content_untouched() {
        let html = "<div style=\"color:red\"><img src=\"data:image/png;base64,AA==\" alt=\"metadata\"><p>meta base</p></div>";
        assert_eq!(strip_active_markup(html), html);
    }

    #[test]
    fn keeps_img_with_data_image_src() {
        let out = strip_active_markup("<img src=\"data:image/png;base64,AAAA\" alt=\"logo\" width=\"120\">");
        assert!(out.contains("<img"));
        assert!(out.contains("data:image/png;base64,AAAA"));
        assert!(out.contains("alt=\"logo\""));
        assert!(out.contains("width=\"120\""));
    }

    #[test]
    fn keeps_img_with_https_src() {
        assert!(strip_active_markup("<img src=\"https://cdn.example/logo.png\">").contains("https://cdn.example/logo.png"));
    }

    #[test]
    fn strips_data_text_html_src_but_keeps_the_element() {
        let out = strip_active_markup("<img src=\"data:text/html,<script>alert(1)</script>\" alt=\"x\">");
        assert!(!out.contains("data:text/html"));
        assert!(!out.contains("<script"));
        assert!(out.contains("<img"));
        assert!(out.contains("alt=\"x\""));
    }

    #[test]
    fn strips_javascript_src() {
        let out = strip_active_markup("<img src=\"javascript:alert(1)\">");
        assert!(!out.contains("javascript:"));
        assert!(out.contains("<img"));
    }

    #[test]
    fn strips_onerror_from_img() {
        let out = strip_active_markup("<img src=\"https://cdn.example/logo.png\" onerror=\"alert(1)\">");
        assert!(!out.contains("onerror"));
        assert!(!out.contains("alert(1)"));
        assert!(out.contains("https://cdn.example/logo.png"));
    }

    #[test]
    fn strips_inline_event_handlers_on_any_element() {
        let out = strip_active_markup("<a href=\"/x\" onclick=\"steal()\">x</a>");
        assert!(!out.contains("onclick"));
        assert!(!out.contains("steal()"));
        assert!(out.contains("href=\"/x\""));
    }

    #[test]
    fn strips_script_tags() {
        assert_eq!(strip_active_markup("<p>hi</p><script>alert(1)</script>"), "<p>hi</p>");
    }

    #[test]
    fn http_image_src_is_kept() {
        assert!(strip_active_markup("<img src=\"http://example.com/pixel.png\">").contains("src=\"http://example.com/pixel.png\""));
    }

    #[test]
    fn schemeless_and_cid_sources() {
        assert!(strip_active_markup("<img src=\"//cdn.example/a.png\">").contains("src="));
        assert!(!strip_active_markup("<img src=\"cid:abc\">").contains("cid:"));
    }
}
