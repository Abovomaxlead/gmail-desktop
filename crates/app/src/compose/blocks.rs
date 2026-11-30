//! The two HTML blocks the composer keeps *outside* the editable Markdown body, and how they travel in a
//! message: the **signature** (`<div data-signature="1">`, the marker the Electron composer used, so
//! drafts written by either build reopen the same way) and the **quoted original** of a forward
//! (`<div data-compose-quoted="1">`).
//!
//! Why not edit them as text: a signature is rich markup (logo, links, tables) and the original of a
//! forwarded newsletter is arbitrary HTML. Flattening either to Markdown would destroy it, and Gmail
//! itself keeps both as untouched blocks. So the body is Markdown, the signature and the quote are
//! carried as sanitised HTML, shown read-only in the composer and appended at send time. Reopening a
//! draft finds them again by their markers. A forward seed (`gn_core::forward::forward_seed`) has no
//! markers; [`split_forward`] separates its header lines (editable text) from the original (quoted).

/// Marker attribute of the signature wrapper.
pub const SIGNATURE_ATTR: &str = "data-signature";
/// Marker attribute of the quoted-original wrapper.
pub const QUOTE_ATTR: &str = "data-compose-quoted";

const FORWARD_BANNER: &str = "<br><br>---------- Forwarded message ----------<br>";

/// Byte range of the `<div ... attr="1" ...>` block and its matching `</div>`. An unbalanced block runs
/// to the end of `html` (a hand-edited draft keeps its content rather than losing it).
fn find_block(html: &str, attr: &str) -> Option<(usize, usize)> {
    let lower = html.to_ascii_lowercase();
    let needle_a = format!("{attr}=\"1\"");
    let needle_b = format!("{attr}='1'");
    let mut search_from = 0;
    let start = loop {
        let open = lower[search_from..].find("<div")? + search_from;
        let tag_end = lower[open..].find('>')? + open;
        let tag = &lower[open..=tag_end];
        if tag.contains(&needle_a) || tag.contains(&needle_b) {
            break open;
        }
        search_from = open + 4;
    };
    let mut depth = 0i32;
    let mut i = start;
    while let Some(rel) = lower[i..].find("<") {
        let at = i + rel;
        let rest = &lower[at..];
        if rest.starts_with("</div") {
            depth -= 1;
            let close_end = lower[at..].find('>').map_or(lower.len(), |e| at + e + 1);
            if depth == 0 {
                return Some((start, close_end));
            }
            i = close_end;
        } else if rest.starts_with("<div") && rest[4..].starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/') {
            depth += 1;
            i = at + 4;
        } else {
            i = at + 1;
        }
    }
    Some((start, html.len()))
}

/// The inner HTML of the marked block, if present.
fn block_inner(html: &str, attr: &str) -> Option<(usize, usize, String)> {
    let (start, end) = find_block(html, attr)?;
    let block = &html[start..end];
    let open_end = block.find('>')? + 1;
    let inner_end = block.to_ascii_lowercase().rfind("</div").filter(|&p| p >= open_end).unwrap_or(block.len());
    Some((start, end, block[open_end..inner_end].to_string()))
}

/// Removes the marked block, returning `(html without it, its inner html)`.
pub fn take_block(html: &str, attr: &str) -> (String, Option<String>) {
    match block_inner(html, attr) {
        Some((start, end, inner)) => (format!("{}{}", &html[..start], &html[end..]), Some(inner)),
        None => (html.to_string(), None),
    }
}

/// Wraps `inner` in a marked block.
pub fn wrap_block(attr: &str, inner: &str) -> String {
    format!("<div {attr}=\"1\">{inner}</div>")
}

/// Splits a forward seed into its editable header lines and the quoted original. Anything that is not
/// a forward seed comes back unchanged with no quote.
pub fn split_forward(html: &str) -> (String, Option<String>) {
    if !html.starts_with(FORWARD_BANNER) {
        return (html.to_string(), None);
    }
    // Header values are HTML-escaped, so the first `<br><br>` after the banner ends the header block.
    let Some(rel) = html[FORWARD_BANNER.len()..].find("<br><br>") else { return (html.to_string(), None) };
    let end = FORWARD_BANNER.len() + rel + "<br><br>".len();
    let quoted = &html[end..];
    if quoted.trim().is_empty() {
        return (html[..end].to_string(), None);
    }
    (html[..end].to_string(), Some(quoted.to_string()))
}

/// Everything a seed's HTML breaks into.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeedParts {
    /// HTML of the editable part (converted to Markdown by the caller).
    pub body_html: String,
    pub signature_html: Option<String>,
    pub quoted_html: Option<String>,
}

/// Separates a seed's HTML into body, signature and quoted original.
pub fn split_seed(html: &str) -> SeedParts {
    let (rest, signature) = take_block(html, SIGNATURE_ATTR);
    let (rest, marked_quote) = take_block(&rest, QUOTE_ATTR);
    let (body, forwarded) = if marked_quote.is_some() { (rest, None) } else { split_forward(&rest) };
    SeedParts {
        body_html: body,
        signature_html: signature.filter(|s| !s.trim().is_empty()),
        quoted_html: marked_quote.or(forwarded).filter(|s| !s.trim().is_empty()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_a_nested_signature_block() {
        let html = "<div>hi</div><br><div data-signature=\"1\"><div>Ada</div><div>CEO</div></div><div>tail</div>";
        let (rest, sig) = take_block(html, SIGNATURE_ATTR);
        assert_eq!(rest, "<div>hi</div><br><div>tail</div>");
        assert_eq!(sig.as_deref(), Some("<div>Ada</div><div>CEO</div>"));
    }

    #[test]
    fn unbalanced_block_runs_to_the_end() {
        let (rest, sig) = take_block("a<div data-signature=\"1\">x<div>y", SIGNATURE_ATTR);
        assert_eq!(rest, "a");
        assert_eq!(sig.as_deref(), Some("x<div>y"));
    }

    #[test]
    fn absent_marker_leaves_html_alone() {
        let (rest, sig) = take_block("<div>plain</div>", SIGNATURE_ATTR);
        assert_eq!(rest, "<div>plain</div>");
        assert!(sig.is_none());
        // a div that merely contains the word is not a block
        let (rest, sig) = take_block("<div class=\"x\">data-signature</div>", SIGNATURE_ATTR);
        assert!(sig.is_none());
        assert_eq!(rest, "<div class=\"x\">data-signature</div>");
    }

    #[test]
    fn wrap_then_take_round_trips() {
        let wrapped = wrap_block(SIGNATURE_ATTR, "<b>sig</b>");
        let (rest, sig) = take_block(&format!("body{wrapped}"), SIGNATURE_ATTR);
        assert_eq!(rest, "body");
        assert_eq!(sig.as_deref(), Some("<b>sig</b>"));
    }

    #[test]
    fn splits_a_forward_seed_at_the_header_end() {
        let seed = gn_core::forward::forward_seed(&gn_core::MessageRow {
            id: "m".into(),
            thread_id: "t".into(),
            from: "Bob <bob@y.com>".into(),
            to: "me@x.com".into(),
            cc: String::new(),
            subject: "Numbers".into(),
            date: 1_782_864_000_000,
            header_date: None,
            message_id_header: String::new(),
            references_header: String::new(),
            body_html: Some("<table><tr><td>hi</td></tr></table>".into()),
            body_text: None,
            attachments: vec![],
            label_ids: vec![],
        });
        let (head, quoted) = split_forward(seed.html.as_deref().unwrap());
        assert!(head.ends_with("To: me@x.com<br><br>"), "{head}");
        assert_eq!(quoted.as_deref(), Some("<table><tr><td>hi</td></tr></table>"));
    }

    #[test]
    fn non_forward_html_has_no_quote() {
        assert_eq!(split_forward("<div>x</div>"), ("<div>x</div>".to_string(), None));
    }

    #[test]
    fn split_seed_prefers_markers() {
        let html = format!("<div>b</div>{}{}", wrap_block(QUOTE_ATTR, "<p>orig</p>"), wrap_block(SIGNATURE_ATTR, "sig"));
        let parts = split_seed(&html);
        assert_eq!(parts.body_html, "<div>b</div>");
        assert_eq!(parts.signature_html.as_deref(), Some("sig"));
        assert_eq!(parts.quoted_html.as_deref(), Some("<p>orig</p>"));
    }
}
