//! Markdown to mail HTML, and the pure text edits behind the formatting toolbar.
//!
//! The composer edits a plain multi-line text field; formatting is Markdown (`**bold**`, `*italic*`,
//! `~~strike~~`, `[text](url)`, `- ` / `1. ` lists, `> ` quotes, `` `code` ``). [`to_html`] turns the
//! source into the `html` part of a message. It differs from stock CommonMark rendering in three ways,
//! all so that what a person types is what the recipient reads:
//!
//! * raw HTML in the source is **escaped**, never passed through (a typed `<script>` shows as text);
//! * a single newline is a line break (`<br>`), because people press Enter once to start a new line;
//! * paragraphs are `<div>`s separated by an empty `<div><br></div>`, the structure Gmail's own editor
//!   writes, instead of `<p>` with client-dependent margins.
//!
//! Link and image destinations are limited to `http`, `https`, `mailto` and `tel` (images: `http(s)`).
//! A link with any other scheme degrades to its plain text.

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd, html};

/// Escapes text for an HTML text node.
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// Escapes text for a double-quoted HTML attribute.
pub fn escape_attr(s: &str) -> String {
    escape_html(s).replace('"', "&quot;")
}

/// Whether a link destination may be written into a message.
pub fn is_safe_link(dest: &str) -> bool {
    let d = dest.trim();
    let lower = d.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") || lower.starts_with("tel:")
}

fn is_safe_image(dest: &str) -> bool {
    let lower = dest.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// The HTML body for Markdown `source` (no wrapper element; empty source gives an empty string).
pub fn to_html(source: &str) -> String {
    if source.trim().is_empty() {
        return String::new();
    }
    let options = Options::ENABLE_STRIKETHROUGH;
    let mut events: Vec<Event> = Vec::new();
    // Nesting depth of block containers (lists, quotes): the paragraph gap only applies at the top level.
    let mut depth = 0usize;
    let mut first_top_block = true;
    // Links/images whose destination is unsafe: their start/end events are dropped, the text stays.
    let mut dropped: Vec<bool> = Vec::new();
    for event in Parser::new_ext(source, options) {
        match event {
            Event::Html(s) | Event::InlineHtml(s) => {
                // Raw HTML is text: shown literally, escaped by the renderer.
                for (i, line) in s.trim_end_matches('\n').split('\n').enumerate() {
                    if i > 0 {
                        events.push(Event::HardBreak);
                    }
                    events.push(Event::Text(CowStr::Boxed(line.to_string().into_boxed_str())));
                }
            }
            Event::SoftBreak => events.push(Event::HardBreak),
            Event::Start(Tag::Paragraph | Tag::HtmlBlock) => {
                if depth == 0 {
                    if !first_top_block {
                        events.push(Event::Html(CowStr::Borrowed("<div><br></div>\n")));
                    }
                    first_top_block = false;
                    events.push(Event::Html(CowStr::Borrowed("<div>")));
                } else {
                    events.push(Event::Html(CowStr::Borrowed("<div>")));
                }
            }
            Event::End(TagEnd::Paragraph | TagEnd::HtmlBlock) => events.push(Event::Html(CowStr::Borrowed("</div>\n"))),
            Event::Start(tag) => {
                match &tag {
                    Tag::List(_) | Tag::BlockQuote(_) | Tag::CodeBlock(_) | Tag::Heading { .. } => {
                        if depth == 0 {
                            if !first_top_block {
                                events.push(Event::Html(CowStr::Borrowed("<div><br></div>\n")));
                            }
                            first_top_block = false;
                        }
                        if matches!(tag, Tag::List(_) | Tag::BlockQuote(_)) {
                            depth += 1;
                        }
                    }
                    _ => {}
                }
                match &tag {
                    Tag::Link { dest_url, .. } => {
                        let drop = !is_safe_link(dest_url);
                        dropped.push(drop);
                        if !drop {
                            events.push(Event::Start(tag));
                        }
                    }
                    Tag::Image { dest_url, .. } => {
                        let drop = !is_safe_image(dest_url);
                        dropped.push(drop);
                        if !drop {
                            events.push(Event::Start(tag));
                        }
                    }
                    Tag::CodeBlock(CodeBlockKind::Fenced(_)) => events.push(Event::Start(Tag::CodeBlock(CodeBlockKind::Indented))),
                    _ => events.push(Event::Start(tag)),
                }
            }
            Event::End(end) => {
                match end {
                    TagEnd::List(_) | TagEnd::BlockQuote(_) => depth = depth.saturating_sub(1),
                    _ => {}
                }
                match end {
                    TagEnd::Link | TagEnd::Image => {
                        if !dropped.pop().unwrap_or(false) {
                            events.push(Event::End(end));
                        }
                    }
                    _ => events.push(Event::End(end)),
                }
            }
            other => events.push(other),
        }
    }
    let mut out = String::new();
    html::push_html(&mut out, events.into_iter());
    out.trim_end().to_string()
}

// --- editing -------------------------------------------------------------------------------------

/// A replacement of `range` in the source by `insert`, and where the selection lands afterwards
/// (byte offsets into the *new* text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub insert: String,
    pub selection: Range<usize>,
}

impl Edit {
    /// Applies the edit to `text`.
    pub fn apply(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len() + self.insert.len());
        out.push_str(&text[..self.range.start]);
        out.push_str(&self.insert);
        out.push_str(&text[self.range.end..]);
        out
    }
}

/// Wraps the selection in `left`/`right` markers (bold, italic, strike, code). Toggles: when the markers
/// already surround the selection they are removed. With an empty selection the markers are inserted
/// with the caret between them.
pub fn wrap(text: &str, sel: Range<usize>, left: &str, right: &str) -> Edit {
    let sel = clamp(text, sel);
    let before = &text[..sel.start];
    let after = &text[sel.end..];
    if before.ends_with(left) && after.starts_with(right) && !(left.is_empty() && right.is_empty()) {
        let start = sel.start - left.len();
        let end = sel.end + right.len();
        let inner = text[sel.clone()].to_string();
        return Edit { range: start..end, selection: start..start + inner.len(), insert: inner };
    }
    let selected = &text[sel.clone()];
    let insert = format!("{left}{selected}{right}");
    let inner_start = sel.start + left.len();
    Edit { range: sel.clone(), selection: inner_start..inner_start + selected.len(), insert }
}

/// A line prefix the toolbar toggles on whole lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinePrefix {
    Bullet,
    Numbered,
    Quote,
}

impl LinePrefix {
    fn for_line(self, n: usize) -> String {
        match self {
            LinePrefix::Bullet => "- ".to_string(),
            LinePrefix::Numbered => format!("{}. ", n + 1),
            LinePrefix::Quote => "> ".to_string(),
        }
    }

    /// Length of this prefix kind at the start of `line`, if present.
    fn strip_len(self, line: &str) -> Option<usize> {
        match self {
            LinePrefix::Bullet => ["- ", "* ", "+ "].iter().find(|p| line.starts_with(**p)).map(|p| p.len()),
            LinePrefix::Quote => line.strip_prefix("> ").map(|_| 2).or_else(|| line.strip_prefix('>').map(|_| 1)),
            LinePrefix::Numbered => {
                let digits = line.chars().take_while(char::is_ascii_digit).count();
                (digits > 0 && line[digits..].starts_with(". ")).then_some(digits + 2)
            }
        }
    }
}

/// Toggles a list/quote prefix on every line touched by the selection: lines that all carry it lose it,
/// otherwise every touched line gets it (numbered lists count 1, 2, 3 ...). Blank lines are skipped
/// unless the selection is a single blank line.
pub fn toggle_prefix(text: &str, sel: Range<usize>, prefix: LinePrefix) -> Edit {
    let sel = clamp(text, sel);
    let start = text[..sel.start].rfind('\n').map_or(0, |i| i + 1);
    let end_probe = if sel.end > sel.start && text[..sel.end].ends_with('\n') { sel.end - 1 } else { sel.end };
    let end = text[end_probe..].find('\n').map_or(text.len(), |i| end_probe + i);
    let block = &text[start..end];
    let lines: Vec<&str> = block.split('\n').collect();
    let editable: Vec<bool> = lines.iter().map(|l| !l.trim().is_empty() || lines.len() == 1).collect();
    let all_prefixed = lines.iter().zip(&editable).filter(|(_, e)| **e).all(|(l, _)| prefix.strip_len(l).is_some());
    let mut n = 0usize;
    let rewritten: Vec<String> = lines
        .iter()
        .zip(&editable)
        .map(|(line, edit)| {
            if !edit {
                return (*line).to_string();
            }
            if all_prefixed {
                let cut = prefix.strip_len(line).unwrap_or(0);
                line[cut..].to_string()
            } else {
                // Replace a different list marker rather than stacking two.
                let base = [LinePrefix::Bullet, LinePrefix::Numbered]
                    .into_iter()
                    .filter(|p| *p != prefix && matches!(prefix, LinePrefix::Bullet | LinePrefix::Numbered))
                    .find_map(|p| p.strip_len(line))
                    .or_else(|| prefix.strip_len(line))
                    .unwrap_or(0);
                let out = format!("{}{}", prefix.for_line(n), &line[base..]);
                n += 1;
                out
            }
        })
        .collect();
    let insert = rewritten.join("\n");
    let selection = start..start + insert.len();
    Edit { range: start..end, insert, selection }
}

/// Inserts a Markdown link. A non-empty `label` is the display text; otherwise the URL itself is used.
pub fn link(text: &str, sel: Range<usize>, label: &str, url: &str) -> Edit {
    let sel = clamp(text, sel);
    let shown = if label.trim().is_empty() { url } else { label.trim() };
    let insert = format!("[{}]({})", escape_link_text(shown), url.replace(' ', "%20").replace(')', "%29"));
    let end = sel.start + insert.len();
    Edit { range: sel.clone(), selection: end..end, insert }
}

pub fn escape_link_text(s: &str) -> String {
    s.replace('\\', "\\\\").replace('[', "\\[").replace(']', "\\]")
}

/// Inserts an image reference (`![](url)`).
pub fn image(text: &str, sel: Range<usize>, url: &str) -> Edit {
    let sel = clamp(text, sel);
    let insert = format!("![]({})", url.replace(' ', "%20").replace(')', "%29"));
    let end = sel.start + insert.len();
    Edit { range: sel.clone(), selection: end..end, insert }
}

/// Code: inline backticks for a single-line selection, a fenced block when it spans lines.
pub fn code(text: &str, sel: Range<usize>) -> Edit {
    let sel = clamp(text, sel);
    if text[sel.clone()].contains('\n') {
        let inner = text[sel.clone()].trim_matches('\n');
        let insert = format!("```\n{inner}\n```");
        let selection = sel.start + 4..sel.start + 4 + inner.len();
        Edit { range: sel, insert, selection }
    } else {
        wrap(text, sel, "`", "`")
    }
}

/// Text inserted at the caret (emoji, signature, a block of proposed times). Replaces the selection.
pub fn insert(text: &str, sel: Range<usize>, what: &str) -> Edit {
    let sel = clamp(text, sel);
    let end = sel.start + what.len();
    Edit { range: sel, insert: what.to_string(), selection: end..end }
}

/// Strips Markdown formatting markers, leaving the readable text ("remove formatting").
pub fn strip_formatting(text: &str, sel: Range<usize>) -> Edit {
    let sel = clamp(text, sel);
    let (range, source) = if sel.is_empty() { (0..text.len(), text) } else { (sel.clone(), &text[sel]) };
    let mut plain = String::new();
    let mut in_code_block = false;
    for event in Parser::new_ext(source, Options::ENABLE_STRIKETHROUGH) {
        match event {
            Event::Text(t) | Event::Code(t) => plain.push_str(&t),
            Event::SoftBreak | Event::HardBreak => plain.push('\n'),
            Event::Start(Tag::CodeBlock(_)) => in_code_block = true,
            Event::End(TagEnd::CodeBlock) => in_code_block = false,
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_)) => plain.push_str("\n\n"),
            Event::End(TagEnd::Item) => plain.push('\n'),
            Event::Html(t) | Event::InlineHtml(t) => plain.push_str(&t),
            _ => {}
        }
    }
    let _ = in_code_block;
    let plain = plain.trim_end().to_string();
    let end = range.start + plain.len();
    Edit { range, selection: range_start_to(end), insert: plain }
}

fn range_start_to(end: usize) -> Range<usize> {
    end..end
}

fn clamp(text: &str, sel: Range<usize>) -> Range<usize> {
    let mut s = sel.start.min(text.len());
    let mut e = sel.end.min(text.len()).max(s);
    while s > 0 && !text.is_char_boundary(s) {
        s -= 1;
    }
    while e < text.len() && !text.is_char_boundary(e) {
        e += 1;
    }
    s..e.max(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_source_is_empty_html() {
        assert_eq!(to_html(""), "");
        assert_eq!(to_html("  \n "), "");
    }

    #[test]
    fn paragraphs_are_divs_with_a_blank_gap() {
        assert_eq!(to_html("one\n\ntwo"), "<div>one</div>\n<div><br></div>\n<div>two</div>");
    }

    #[test]
    fn single_newline_is_a_line_break() {
        assert_eq!(to_html("a\nb"), "<div>a<br />\nb</div>");
    }

    #[test]
    fn inline_formatting() {
        assert_eq!(
            to_html("**b** *i* ~~s~~ `c`"),
            "<div><strong>b</strong> <em>i</em> <del>s</del> <code>c</code></div>"
        );
    }

    #[test]
    fn raw_html_is_escaped() {
        assert_eq!(to_html("<script>alert(1)</script>"), "<div>&lt;script&gt;alert(1)&lt;/script&gt;</div>");
        let out = to_html("hi <b>x</b> & <i>y</i>");
        assert!(!out.contains("<b>"), "{out}");
        assert!(out.contains("&lt;b&gt;"), "{out}");
        assert!(out.contains("&amp;"), "{out}");
    }

    #[test]
    fn links_keep_safe_schemes_only() {
        assert_eq!(to_html("[a](https://x.example/p?q=1)"), "<div><a href=\"https://x.example/p?q=1\">a</a></div>");
        assert_eq!(to_html("[m](mailto:a@b.c)"), "<div><a href=\"mailto:a@b.c\">m</a></div>");
        let evil = to_html("[click](javascript:alert(1))");
        assert_eq!(evil, "<div>click</div>");
        assert!(!to_html("[x](data:text/html;base64,AAAA)").contains("href"));
    }

    #[test]
    fn images_need_http() {
        assert!(to_html("![a](https://x.example/a.png)").contains("<img src=\"https://x.example/a.png\""));
        assert!(!to_html("![a](file:///etc/passwd)").contains("<img"));
    }

    #[test]
    fn lists_and_quotes() {
        let html = to_html("- a\n- b\n\n1. x\n2. y\n\n> quoted");
        assert!(html.contains("<ul>"), "{html}");
        assert!(html.contains("<li>a</li>"), "{html}");
        assert!(html.contains("<ol>"), "{html}");
        assert!(html.contains("<blockquote>"), "{html}");
        assert!(html.contains("quoted"), "{html}");
    }

    #[test]
    fn code_blocks_are_escaped() {
        let html = to_html("```\n<a> & b\n```");
        assert!(html.contains("<pre><code>"), "{html}");
        assert!(html.contains("&lt;a&gt; &amp; b"), "{html}");
    }

    #[test]
    fn wrap_inserts_and_toggles() {
        let e = wrap("hello world", 6..11, "**", "**");
        assert_eq!(e.apply("hello world"), "hello **world**");
        assert_eq!(e.selection, 8..13);
        let back = wrap("hello **world**", 8..13, "**", "**");
        assert_eq!(back.apply("hello **world**"), "hello world");
        assert_eq!(back.selection, 6..11);
        let empty = wrap("ab", 1..1, "*", "*");
        assert_eq!(empty.apply("ab"), "a**b");
        assert_eq!(empty.selection, 2..2);
    }

    #[test]
    fn wrap_respects_char_boundaries() {
        let text = "héllo";
        let e = wrap(text, 1..2, "*", "*");
        assert_eq!(e.apply(text), "h*é*llo");
    }

    #[test]
    fn bullet_and_numbered_prefixes_toggle() {
        let text = "one\ntwo\nthree";
        let e = toggle_prefix(text, 0..text.len(), LinePrefix::Bullet);
        assert_eq!(e.apply(text), "- one\n- two\n- three");
        let off = toggle_prefix("- one\n- two", 0..11, LinePrefix::Bullet);
        assert_eq!(off.apply("- one\n- two"), "one\ntwo");
        let num = toggle_prefix(text, 0..text.len(), LinePrefix::Numbered);
        assert_eq!(num.apply(text), "1. one\n2. two\n3. three");
        // switching list kind replaces the marker
        let swap = toggle_prefix("- one\n- two", 0..11, LinePrefix::Numbered);
        assert_eq!(swap.apply("- one\n- two"), "1. one\n2. two");
    }

    #[test]
    fn prefix_only_touches_selected_lines() {
        let text = "a\nb\nc";
        let e = toggle_prefix(text, 2..3, LinePrefix::Quote);
        assert_eq!(e.apply(text), "a\n> b\nc");
    }

    #[test]
    fn link_and_image_edits() {
        let e = link("see ", 4..4, "site", "https://x.example");
        assert_eq!(e.apply("see "), "see [site](https://x.example)");
        let bare = link("", 0..0, "", "https://x.example");
        assert_eq!(bare.apply(""), "[https://x.example](https://x.example)");
        assert_eq!(image("", 0..0, "https://x.example/a.png").apply(""), "![](https://x.example/a.png)");
    }

    #[test]
    fn code_inline_or_fenced() {
        assert_eq!(code("a b", 0..1).apply("a b"), "`a` b");
        assert_eq!(code("x\ny", 0..3).apply("x\ny"), "```\nx\ny\n```");
    }

    #[test]
    fn strip_formatting_keeps_text() {
        let src = "**bold** and [link](https://x.example)";
        let e = strip_formatting(src, 0..0);
        assert_eq!(e.apply(src), "bold and link");
    }
}
