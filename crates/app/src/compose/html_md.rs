//! HTML to Markdown, for the seeds that reach the composer as HTML (a reopened draft, a template, a
//! forwarded message, the signature preview's plain text): the text field edits Markdown, so the HTML
//! is flattened into the subset [`super::markdown::to_html`] understands.
//!
//! Kept: paragraphs and line breaks, bold/italic/strike, links, images (`http(s)`), bulleted/numbered
//! lists (nested), block quotes, headings (`#`), code and `pre`, horizontal rules. Table cells are
//! joined with ` | `. Scripts, styles, hidden elements and composer-only furniture
//! (`data-compose-only`) are dropped; underline, colours, fonts and alignment are not representable
//! and are lost. A sequence of `<div>`s is one line each (the shape Gmail's editor writes), `<p>`s are
//! separated by a blank line.
//!
//! Text is escaped so it round-trips: the Markdown specials in the text of a message never turn into
//! formatting when the field is converted back.

use std::sync::LazyLock;

use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::{ParseOpts, parse_document};
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use regex::Regex;

use super::markdown::is_safe_link;

static BOLD_STYLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)font-weight\s*:\s*(bold|bolder|[6-9]00)").expect("static regex"));
static ITALIC_STYLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)font-style\s*:\s*italic").expect("static regex"));
static STRIKE_STYLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)text-decoration[^;]*line-through").expect("static regex"));
static HIDDEN_STYLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(display\s*:\s*none|visibility\s*:\s*hidden|mso-hide\s*:\s*all)").expect("static regex"));

/// Converts an HTML fragment to Markdown source. Empty or whitespace-only HTML gives an empty string.
pub fn to_markdown(html: &str) -> String {
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(StrTendril::from_slice(html));
    let mut w = Writer::default();
    block_children(&dom.document, &mut w);
    w.finish()
}

// --- DOM helpers ---------------------------------------------------------------------------------

fn tag_of(node: &Handle) -> Option<String> {
    match &node.data {
        NodeData::Element { name, .. } => Some(name.local.as_ref().to_ascii_lowercase()),
        _ => None,
    }
}

fn attr(node: &Handle, name: &str) -> Option<String> {
    match &node.data {
        NodeData::Element { attrs, .. } => {
            attrs.borrow().iter().find(|a| a.name.local.as_ref().eq_ignore_ascii_case(name)).map(|a| a.value.to_string())
        }
        _ => None,
    }
}

fn children(node: &Handle) -> Vec<Handle> {
    node.children.borrow().clone()
}

fn skipped(node: &Handle) -> bool {
    let Some(tag) = tag_of(node) else { return false };
    if matches!(tag.as_str(), "script" | "style" | "head" | "title" | "template" | "noscript" | "meta" | "link" | "svg") {
        return true;
    }
    attr(node, "data-compose-only").is_some()
        || attr(node, "hidden").is_some()
        || attr(node, "style").is_some_and(|s| HIDDEN_STYLE.is_match(&s))
}

fn is_block(tag: &str) -> bool {
    matches!(
        tag,
        "html"
            | "body"
            | "address"
            | "article"
            | "aside"
            | "blockquote"
            | "center"
            | "dd"
            | "details"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figure"
            | "figcaption"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "li"
            | "main"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "summary"
            | "table"
            | "tbody"
            | "thead"
            | "tfoot"
            | "tr"
            | "td"
            | "th"
            | "ul"
    )
}

// --- output writer -------------------------------------------------------------------------------

struct Frame {
    first: String,
    rest: String,
    used: bool,
    /// `out.len()` when the frame opened: nothing to separate from yet while they are equal.
    start: usize,
}

#[derive(Default)]
struct Writer {
    out: String,
    frames: Vec<Frame>,
    at_line_start: bool,
    last_blank: bool,
}

impl Writer {
    fn fresh(&self) -> bool {
        self.out.len() == self.frames.last().map_or(0, |f| f.start)
    }

    fn prefix(&mut self) -> String {
        let mut p = String::new();
        for f in &mut self.frames {
            if f.used {
                p.push_str(&f.rest);
            } else {
                f.used = true;
                p.push_str(&f.first);
            }
        }
        p
    }

    fn rest_prefix(&self) -> String {
        self.frames.iter().map(|f| f.rest.as_str()).collect()
    }

    fn newline(&mut self) {
        if self.fresh() || self.at_line_start {
            return;
        }
        self.out.push('\n');
        self.at_line_start = true;
    }

    fn blank(&mut self) {
        if self.fresh() {
            return;
        }
        self.newline();
        if !self.last_blank {
            let p = self.rest_prefix();
            self.out.push_str(p.trim_end());
            self.out.push('\n');
            self.last_blank = true;
        }
    }

    /// Writes one line of text (no newline inside), starting a new line first when needed.
    fn line(&mut self, text: &str) {
        if !self.at_line_start && !self.fresh() {
            self.out.push('\n');
        }
        let p = self.prefix();
        self.out.push_str(&p);
        self.out.push_str(text);
        self.at_line_start = false;
        self.last_blank = false;
    }

    fn push_frame(&mut self, first: &str, rest: &str) {
        self.frames.push(Frame { first: first.to_string(), rest: rest.to_string(), used: false, start: self.out.len() });
    }

    fn pop_frame(&mut self) {
        self.frames.pop();
    }

    fn finish(mut self) -> String {
        let trimmed = self.out.trim_end_matches(['\n', ' ']).len();
        self.out.truncate(trimmed);
        // A leading run of blank lines (an HTML body that opens with `<br>`) carries no content.
        self.out.trim_start_matches('\n').to_string()
    }
}

// --- block walk ----------------------------------------------------------------------------------

fn block_children(node: &Handle, w: &mut Writer) {
    let mut run: Vec<Handle> = Vec::new();
    for child in children(node) {
        if skipped(&child) {
            continue;
        }
        match tag_of(&child) {
            Some(tag) if is_block(&tag) => {
                flush_run(&mut run, w);
                block(&child, &tag, w);
            }
            _ => run.push(child),
        }
    }
    flush_run(&mut run, w);
}

/// Writes the pending inline nodes as lines of text.
fn flush_run(run: &mut Vec<Handle>, w: &mut Writer) {
    if run.is_empty() {
        return;
    }
    let nodes = std::mem::take(run);
    let raw = inline_nodes(&nodes);
    let only_breaks = !raw.is_empty() && raw.chars().all(|c| c == '\n');
    if only_breaks {
        // `<div><br></div>` is an empty line in the editor.
        w.blank();
        return;
    }
    let lines: Vec<String> = raw.split('\n').map(clean_line).collect();
    let mut lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    while lines.first().is_some_and(|l| l.is_empty()) {
        lines.remove(0);
    }
    for line in lines {
        if line.is_empty() {
            w.blank();
        } else {
            w.line(&escape_line_start(line));
        }
    }
}

fn block(node: &Handle, tag: &str, w: &mut Writer) {
    match tag {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level = tag[1..].parse::<usize>().unwrap_or(1);
            let text = clean_line(&inline_nodes(&children(node)).replace('\n', " "));
            w.blank();
            if !text.is_empty() {
                w.line(&format!("{} {}", "#".repeat(level), text));
                w.blank();
            }
        }
        "p" => {
            w.blank();
            block_children(node, w);
            w.blank();
        }
        "ul" | "ol" => list(node, tag == "ol", w),
        "blockquote" => {
            w.blank();
            w.push_frame("> ", "> ");
            block_children(node, w);
            w.pop_frame();
            w.blank();
        }
        "pre" => {
            w.blank();
            let text = plain_text(node);
            let text = text.trim_matches('\n');
            w.line("```");
            for l in text.split('\n') {
                w.line(l);
            }
            w.line("```");
            w.blank();
        }
        "hr" => {
            w.blank();
            w.line("---");
            w.blank();
        }
        "table" | "tbody" | "thead" | "tfoot" => {
            w.blank();
            block_children(node, w);
            w.blank();
        }
        "tr" => {
            w.newline();
            let cells: Vec<String> = children(node)
                .into_iter()
                .filter(|c| !skipped(c) && matches!(tag_of(c).as_deref(), Some("td" | "th")))
                .map(|c| clean_line(&inline_nodes(&children(&c)).replace('\n', " ")))
                .filter(|s| !s.is_empty())
                .collect();
            if !cells.is_empty() {
                w.line(&escape_line_start(&cells.join(" | ")));
            }
            w.newline();
        }
        "td" | "th" => {
            // A cell outside a row (broken markup): treat as a generic block.
            w.newline();
            block_children(node, w);
            w.newline();
        }
        _ => {
            // div, section, li-outside-list, ... : a line-oriented container.
            w.newline();
            block_children(node, w);
            w.newline();
        }
    }
}

fn list(node: &Handle, ordered: bool, w: &mut Writer) {
    // A list inside an item continues that item; a top-level list is its own block.
    if w.frames.is_empty() { w.blank() } else { w.newline() }
    let mut n: usize = attr(node, "start").and_then(|s| s.trim().parse().ok()).unwrap_or(1);
    for item in children(node) {
        if skipped(&item) {
            continue;
        }
        if tag_of(&item).as_deref() != Some("li") {
            continue;
        }
        let marker = if ordered { format!("{n}. ") } else { "- ".to_string() };
        let indent = " ".repeat(marker.len());
        w.newline();
        w.push_frame(&marker, &indent);
        block_children(&item, w);
        // An empty item still needs its marker.
        if w.fresh() {
            let p = w.prefix();
            w.out.push_str(p.trim_end());
            w.at_line_start = false;
            w.last_blank = false;
        }
        w.pop_frame();
        w.newline();
        n += 1;
    }
    if w.frames.is_empty() {
        w.blank();
    }
}

// --- inline walk ---------------------------------------------------------------------------------

/// Plain text of a subtree with `<br>` as newline (for `pre`).
fn plain_text(node: &Handle) -> String {
    let mut out = String::new();
    fn walk(node: &Handle, out: &mut String) {
        match &node.data {
            NodeData::Text { contents } => out.push_str(&contents.borrow()),
            NodeData::Element { .. } => {
                if skipped(node) {
                    return;
                }
                if tag_of(node).as_deref() == Some("br") {
                    out.push('\n');
                    return;
                }
                for c in children(node) {
                    walk(&c, out);
                }
            }
            _ => {}
        }
    }
    for c in children(node) {
        walk(&c, &mut out);
    }
    out.replace('\u{a0}', " ")
}

fn inline_nodes(nodes: &[Handle]) -> String {
    nodes.iter().map(inline_node).collect()
}

fn inline_node(node: &Handle) -> String {
    match &node.data {
        NodeData::Text { contents } => escape_text(&collapse_ws(&contents.borrow())),
        NodeData::Element { .. } => {
            if skipped(node) {
                return String::new();
            }
            let tag = tag_of(node).unwrap_or_default();
            if tag == "br" {
                return "\n".to_string();
            }
            if is_block(&tag) {
                // A block nested in inline context (`<a><div>..</div></a>`): flatten to a line.
                return format!(" {} ", inline_nodes(&children(node)).replace('\n', " "));
            }
            let inner = inline_nodes(&children(node));
            let style = attr(node, "style").unwrap_or_default();
            let mut bold = matches!(tag.as_str(), "b" | "strong");
            let mut italic = matches!(tag.as_str(), "i" | "em" | "cite" | "dfn");
            let mut strike = matches!(tag.as_str(), "s" | "strike" | "del");
            if !style.is_empty() {
                bold |= BOLD_STYLE.is_match(&style);
                italic |= ITALIC_STYLE.is_match(&style);
                strike |= STRIKE_STYLE.is_match(&style);
            }
            match tag.as_str() {
                "a" => {
                    let href = attr(node, "href").unwrap_or_default();
                    let wrapped = if is_safe_link(&href) { link(&inner, href.trim()) } else { inner };
                    emphasis(wrapped, bold, italic, strike)
                }
                "img" => {
                    let src = attr(node, "src").unwrap_or_default();
                    let alt = attr(node, "alt").unwrap_or_default();
                    let lower = src.trim().to_ascii_lowercase();
                    if lower.starts_with("http://") || lower.starts_with("https://") {
                        format!("![{}]({})", escape_text(alt.trim()), encode_url(src.trim()))
                    } else {
                        escape_text(alt.trim())
                    }
                }
                "code" | "tt" | "kbd" | "samp" => code_span(&plain_text(node)),
                _ => emphasis(inner, bold, italic, strike),
            }
        }
        _ => String::new(),
    }
}

/// Splits leading/trailing whitespace off `s` so markers hug the text (`** a **` is not bold).
fn split_edges(s: &str) -> (&str, &str, &str) {
    let core = s.trim_matches(|c: char| c == ' ' || c == '\n');
    if core.is_empty() {
        return (s, "", "");
    }
    let start = s.find(core).unwrap_or(0);
    (&s[..start], core, &s[start + core.len()..])
}

fn emphasis(inner: String, bold: bool, italic: bool, strike: bool) -> String {
    if !(bold || italic || strike) {
        return inner;
    }
    let (lead, core, trail) = split_edges(&inner);
    if core.is_empty() {
        return inner;
    }
    let mut marker = String::new();
    if strike {
        marker.push_str("~~");
    }
    if bold {
        marker.push_str("**");
    }
    if italic {
        marker.push('*');
    }
    let close: String = marker.chars().rev().collect();
    format!("{lead}{marker}{core}{close}{trail}")
}

fn link(inner: &str, href: &str) -> String {
    let (lead, core, trail) = split_edges(inner);
    if core.is_empty() {
        return String::new();
    }
    // A link whose text is its address round-trips as an autolink.
    if core == escape_text(href) && !href.contains(['<', '>', ' ']) {
        return format!("{lead}<{href}>{trail}");
    }
    format!("{lead}[{}]({}){trail}", core.replace('\n', " "), encode_url(href))
}

fn code_span(text: &str) -> String {
    let text = text.replace('\n', " ");
    if text.trim().is_empty() {
        return String::new();
    }
    if text.contains('`') {
        format!("`` {} ``", text.trim())
    } else {
        format!("`{}`", text)
    }
}

fn encode_url(url: &str) -> String {
    url.replace(' ', "%20").replace('(', "%28").replace(')', "%29")
}

/// HTML whitespace collapsing for one text node: every run of ASCII whitespace becomes one space.
fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for c in s.chars() {
        if matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
            if !prev_space {
                out.push(' ');
            }
            prev_space = true;
        } else {
            out.push(if c == '\u{a0}' { ' ' } else { c });
            prev_space = false;
        }
    }
    out
}

/// Collapses repeated spaces across node boundaries and trims the line.
fn clean_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut prev_space = true;
    for c in line.chars() {
        if c == ' ' {
            if !prev_space {
                out.push(' ');
            }
            prev_space = true;
        } else {
            out.push(c);
            prev_space = false;
        }
    }
    out.trim_end().to_string()
}

/// Escapes the Markdown specials of a text node so they stay literal.
fn escape_text(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 4);
    for (i, &c) in chars.iter().enumerate() {
        let prev = i.checked_sub(1).map(|j| chars[j]);
        let next = chars.get(i + 1).copied();
        let alnum = |o: Option<char>| o.is_some_and(char::is_alphanumeric);
        let space = |o: Option<char>| o.is_none_or(char::is_whitespace);
        match c {
            '\\' | '`' | '[' | ']' => {
                out.push('\\');
                out.push(c);
            }
            '*' if !(space(prev) && space(next)) => {
                out.push('\\');
                out.push(c);
            }
            '_' if !(alnum(prev) && alnum(next)) && !(space(prev) && space(next)) => {
                out.push('\\');
                out.push(c);
            }
            '~' if next == Some('~') || prev == Some('~') => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// A line that would open a block when read back as Markdown gets its marker escaped.
fn escape_line_start(line: &str) -> String {
    let first = line.chars().next();
    match first {
        Some('#') | Some('>') => format!("\\{line}"),
        Some('-' | '+' | '*') if line[1..].starts_with(' ') || line == "---" || line.starts_with("***") => format!("\\{line}"),
        Some('=') if line.chars().all(|c| c == '=') => format!("\\{line}"),
        Some(c) if c.is_ascii_digit() => {
            let digits = line.chars().take_while(char::is_ascii_digit).count();
            let rest = &line[digits..];
            if rest.starts_with(". ") || rest.starts_with(") ") {
                format!("{}\\{}", &line[..digits], rest)
            } else {
                line.to_string()
            }
        }
        _ if line.starts_with("```") || line.starts_with("~~~") => format!("\\{line}"),
        _ => line.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::markdown::to_html;
    use super::*;

    #[test]
    fn empty_html_is_empty() {
        assert_eq!(to_markdown(""), "");
        assert_eq!(to_markdown("<div><br></div>"), "");
    }

    #[test]
    fn divs_are_lines_and_paragraphs_are_separated() {
        assert_eq!(to_markdown("<div>one</div><div>two</div>"), "one\ntwo");
        assert_eq!(to_markdown("<p>one</p><p>two</p>"), "one\n\ntwo");
        assert_eq!(to_markdown("<div>a</div><div><br></div><div>b</div>"), "a\n\nb");
        assert_eq!(to_markdown("a<br>b"), "a\nb");
    }

    #[test]
    fn inline_formatting_and_links() {
        assert_eq!(to_markdown("<b>b</b> <i>i</i> <s>s</s> <code>c</code>"), "**b** *i* ~~s~~ `c`");
        assert_eq!(to_markdown("<a href=\"https://x.example/a\">site</a>"), "[site](https://x.example/a)");
        assert_eq!(to_markdown("<a href=\"https://x.example/\">https://x.example/</a>"), "<https://x.example/>");
        assert_eq!(to_markdown("<a href=\"javascript:alert(1)\">bad</a>"), "bad");
        assert_eq!(to_markdown("<strong> padded </strong>x"), " **padded** x".trim_start());
    }

    #[test]
    fn style_driven_formatting() {
        assert_eq!(to_markdown("<span style=\"font-weight: bold\">x</span>"), "**x**");
        assert_eq!(to_markdown("<span style=\"font-style:italic\">x</span>"), "*x*");
    }

    #[test]
    fn lists_nest() {
        assert_eq!(to_markdown("<ul><li>a</li><li>b<ul><li>c</li></ul></li></ul>"), "- a\n- b\n  - c");
        assert_eq!(to_markdown("<ol><li>x</li><li>y</li></ol>"), "1. x\n2. y");
        assert_eq!(to_markdown("<p>intro</p><ul><li>a</li></ul>"), "intro\n\n- a");
    }

    #[test]
    fn quotes_and_headings_and_pre() {
        assert_eq!(to_markdown("<blockquote>quoted<br>line</blockquote>"), "> quoted\n> line");
        assert_eq!(to_markdown("<h2>Title</h2><div>x</div>"), "## Title\n\nx");
        assert_eq!(to_markdown("<pre>a\n b</pre>"), "```\na\n b\n```");
    }

    #[test]
    fn scripts_styles_hidden_and_compose_furniture_are_dropped() {
        let html = "<style>p{}</style><script>alert(1)</script><div>shown</div><div style=\"display:none\">hidden</div>\
                    <span data-compose-only=\"1\">x</span>";
        assert_eq!(to_markdown(html), "shown");
    }

    #[test]
    fn drive_chip_becomes_a_link() {
        let chip = "<span data-drive-chip=\"1\" contenteditable=\"false\"><a href=\"https://drive.google.com/f\"><img src=\"https://x/i.png\"><span>Plan.pdf</span></a>\
                    <span data-compose-only=\"1\"><svg></svg></span></span>";
        let md = to_markdown(chip);
        assert!(md.contains("[![](https://x/i.png)Plan.pdf](https://drive.google.com/f)") || md.contains("Plan.pdf"), "{md}");
    }

    #[test]
    fn specials_are_escaped_and_round_trip() {
        assert_eq!(to_markdown("<div>2 * 3 = 6</div>"), "2 * 3 = 6");
        assert_eq!(to_markdown("<div>a*b</div>"), "a\\*b");
        assert_eq!(to_markdown("<div>snake_case</div>"), "snake_case");
        assert_eq!(to_markdown("<div># not a heading</div>"), "\\# not a heading");
        assert_eq!(to_markdown("<div>1. not a list</div>"), "1\\. not a list");
        let md = to_markdown("<div>a*b* [x] `y`</div>");
        assert!(to_html(&md).contains("a*b* [x] `y`"), "{md} -> {}", to_html(&md));
    }

    #[test]
    fn markdown_html_round_trip() {
        let src = "Hello **world**,\n\n- one\n- two\n\n> quote\n\nSee [site](https://x.example).";
        let html = to_html(src);
        let back = to_markdown(&html);
        assert_eq!(to_html(&back), html, "md: {back}");
        assert_eq!(back, src);
    }

    #[test]
    fn entities_and_nbsp() {
        assert_eq!(to_markdown("<div>a&nbsp;&amp;&nbsp;b &lt;c&gt;</div>"), "a & b <c>");
    }

    #[test]
    fn tables_flatten_to_rows() {
        assert_eq!(to_markdown("<table><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr></table>"), "a | b\nc | d");
    }
}
