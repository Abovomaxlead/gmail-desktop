//! HTML (and plain text) to [`Document`]. Walks the html5ever DOM, tracking inherited inline style in a
//! [`Ctx`] and accumulating inline runs in a [`Sink`] that is flushed into a paragraph whenever a block
//! boundary is crossed. Whitespace is collapsed the CSS way (outside `pre`/plain text).

use std::sync::{Arc, LazyLock};

use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::{ParseOpts, parse_document};
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use regex::Regex;

use super::{Align, Block, Cell, Document, ImageRef, Para, Run, Style, Table};

#[derive(Clone, Default)]
struct Ctx {
    style: Style,
    align: Align,
    preserve: bool,
}

/// Parses mail HTML into a [`Document`].
pub fn parse_html(html: &str) -> Document {
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(StrTendril::from_slice(html));
    let mut sink = Sink::default();
    let ctx = Ctx::default();
    walk_children(&dom.document, &ctx, &mut sink);
    sink.flush(&ctx, false);
    Document { blocks: sink.blocks }
}

static URL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"https?://[^\s<>"']+"#).expect("static regex"));

/// Plain-text body: whitespace preserved, `http(s)` URLs linkified.
pub fn parse_text(text: &str) -> Document {
    let mut runs = Vec::new();
    let mut last = 0;
    for m in URL_RE.find_iter(text) {
        let url = m.as_str().trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}', '>', '\'', '"']);
        let end = m.start() + url.len();
        if m.start() > last {
            runs.push(Run { text: text[last..m.start()].to_string(), style: Style::default() });
        }
        runs.push(Run {
            text: url.to_string(),
            style: Style { underline: true, link: Some(Arc::from(url)), ..Style::default() },
        });
        last = end;
    }
    if last < text.len() {
        runs.push(Run { text: text[last..].to_string(), style: Style::default() });
    }
    if runs.is_empty() {
        return Document::default();
    }
    Document { blocks: vec![Block::Paragraph(Para { runs, align: Align::Start, preserve: true, spaced: false })] }
}

// --- accumulator ----------------------------------------------------------------------------------

#[derive(Default)]
struct Sink {
    blocks: Vec<Block>,
    runs: Vec<Run>,
}

impl Sink {
    fn at_line_start(&self) -> bool {
        match self.runs.last() {
            None => true,
            Some(r) => r.text.ends_with(['\n', ' ']),
        }
    }

    fn push_text(&mut self, text: &str, ctx: &Ctx) {
        if text.is_empty() {
            return;
        }
        if ctx.preserve {
            self.push_run(text.to_string(), ctx);
            return;
        }
        let mut out = String::with_capacity(text.len());
        let mut prev_space = self.at_line_start();
        for c in text.chars() {
            if matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
            } else {
                out.push(c);
                prev_space = false;
            }
        }
        if !out.is_empty() {
            self.push_run(out, ctx);
        }
    }

    fn push_run(&mut self, text: String, ctx: &Ctx) {
        match self.runs.last_mut() {
            Some(last) if last.style == ctx.style => last.text.push_str(&text),
            _ => self.runs.push(Run { text, style: ctx.style.clone() }),
        }
    }

    fn push_break(&mut self, ctx: &Ctx) {
        self.push_run("\n".into(), ctx);
    }

    /// Ends the current inline flow, emitting it as a paragraph. Whitespace-only flows vanish; a flow of
    /// only `<br>`s becomes one blank line; a single trailing `<br>` does not add a line.
    fn flush(&mut self, ctx: &Ctx, spaced: bool) {
        if self.runs.is_empty() {
            return;
        }
        let mut runs = std::mem::take(&mut self.runs);
        if !ctx.preserve {
            let all: String = runs.iter().map(|r| r.text.as_str()).collect();
            if all.chars().all(|c| matches!(c, ' ' | '\u{a0}')) {
                return;
            }
            if all.chars().all(|c| matches!(c, ' ' | '\n')) {
                self.blocks.push(Block::Paragraph(Para {
                    runs: vec![Run { text: String::new(), style: Style::default() }],
                    align: ctx.align,
                    preserve: false,
                    spaced,
                }));
                return;
            }
            // Leading spaces/newlines, trailing spaces and one trailing newline.
            while let Some(first) = runs.first_mut() {
                let trimmed = first.text.trim_start_matches([' ', '\n']).to_string();
                if trimmed.is_empty() {
                    runs.remove(0);
                } else {
                    first.text = trimmed;
                    break;
                }
            }
            while let Some(last) = runs.last_mut() {
                let trimmed = last.text.trim_end_matches(' ').to_string();
                if trimmed.is_empty() {
                    runs.pop();
                } else {
                    last.text = trimmed;
                    break;
                }
            }
            if let Some(last) = runs.last_mut()
                && last.text.ends_with('\n')
            {
                last.text.pop();
                if last.text.is_empty() {
                    runs.pop();
                }
            }
            if let Some(last) = runs.last_mut() {
                last.text = last.text.trim_end_matches(' ').to_string();
            }
        }
        if runs.is_empty() {
            return;
        }
        self.blocks.push(Block::Paragraph(Para { runs, align: ctx.align, preserve: ctx.preserve, spaced }));
    }
}

// --- DOM helpers ----------------------------------------------------------------------------------

fn tag_of(node: &Handle) -> Option<String> {
    match &node.data {
        NodeData::Element { name, .. } => Some(name.local.as_ref().to_ascii_lowercase()),
        _ => None,
    }
}

fn attr(node: &Handle, name: &str) -> Option<String> {
    match &node.data {
        NodeData::Element { attrs, .. } => attrs
            .borrow()
            .iter()
            .find(|a| a.name.local.as_ref().eq_ignore_ascii_case(name))
            .map(|a| a.value.to_string()),
        _ => None,
    }
}

fn children(node: &Handle) -> Vec<Handle> {
    node.children.borrow().clone()
}

fn css_pairs(style: &str) -> Vec<(String, String)> {
    style
        .split(';')
        .filter_map(|decl| {
            let (k, v) = decl.split_once(':')?;
            Some((k.trim().to_ascii_lowercase(), v.trim().trim_end_matches("!important").trim().to_string()))
        })
        .collect()
}

struct Css(Vec<(String, String)>);

impl Css {
    fn of(node: &Handle) -> Self {
        Self(attr(node, "style").map(|s| css_pairs(&s)).unwrap_or_default())
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

const NAMED_COLORS: [(&str, u32); 17] = [
    ("black", 0x000000),
    ("white", 0xffffff),
    ("red", 0xff0000),
    ("green", 0x008000),
    ("blue", 0x0000ff),
    ("gray", 0x808080),
    ("grey", 0x808080),
    ("silver", 0xc0c0c0),
    ("maroon", 0x800000),
    ("navy", 0x000080),
    ("teal", 0x008080),
    ("purple", 0x800080),
    ("orange", 0xffa500),
    ("yellow", 0xffff00),
    ("olive", 0x808000),
    ("lime", 0x00ff00),
    ("aqua", 0x00ffff),
];

/// A CSS colour (`#rgb`, `#rrggbb`, `rgb()`, a few names) as 0xRRGGBB; `None` for transparent/unknown.
pub(super) fn parse_color(value: &str) -> Option<u32> {
    let v = value.trim().to_ascii_lowercase();
    if let Some(hex) = v.strip_prefix('#') {
        return match hex.len() {
            3 => {
                let mut out = 0u32;
                for c in hex.chars() {
                    let d = c.to_digit(16)?;
                    out = (out << 8) | (d * 17);
                }
                Some(out)
            }
            6 => u32::from_str_radix(hex, 16).ok(),
            _ => None,
        };
    }
    if let Some(args) = v.strip_prefix("rgb").and_then(|r| r.trim_start_matches('a').strip_prefix('(')) {
        let nums: Vec<f32> = args
            .trim_end_matches(')')
            .split([',', ' ', '/'])
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.trim_end_matches('%').parse::<f32>().ok())
            .collect();
        if nums.len() >= 3 {
            if nums.get(3).is_some_and(|a| *a <= 0.0) {
                return None;
            }
            let ch = |n: f32| (n.clamp(0.0, 255.0)) as u32;
            return Some((ch(nums[0]) << 16) | (ch(nums[1]) << 8) | ch(nums[2]));
        }
        return None;
    }
    NAMED_COLORS.iter().find(|(n, _)| *n == v).map(|(_, c)| *c)
}

/// `600`, `600px`, `600.5px` to pixels; percentages and `auto` are not widths we can honour.
fn parse_px(value: &str) -> Option<f32> {
    let v = value.trim().to_ascii_lowercase();
    let n = v.strip_suffix("px").unwrap_or(&v);
    n.parse::<f32>().ok().filter(|n| *n > 0.0)
}

fn is_hidden(node: &Handle, css: &Css) -> bool {
    if attr(node, "hidden").is_some() {
        return true;
    }
    let is = |k: &str, v: &str| css.get(k).is_some_and(|x| x.eq_ignore_ascii_case(v));
    is("display", "none")
        || is("visibility", "hidden")
        || is("mso-hide", "all")
        || css.get("max-height").is_some_and(|v| parse_px(v).is_none() && v.trim_start().starts_with('0'))
}

fn background_of(node: &Handle, css: &Css) -> Option<u32> {
    if let Some(c) = css.get("background-color").and_then(parse_color) {
        return Some(c);
    }
    if let Some(bg) = css.get("background") {
        for token in bg.split_whitespace() {
            if let Some(c) = parse_color(token) {
                return Some(c);
            }
        }
    }
    attr(node, "bgcolor").as_deref().and_then(parse_color)
}

fn align_of(node: &Handle, css: &Css, inherited: Align) -> Align {
    let v = css.get("text-align").map(str::to_string).or_else(|| attr(node, "align")).map(|s| s.to_ascii_lowercase());
    match v.as_deref() {
        Some("center") => Align::Center,
        Some("right" | "end") => Align::End,
        Some("left" | "start") => Align::Start,
        _ => inherited,
    }
}

fn margin_auto(css: &Css) -> bool {
    css.get("margin").is_some_and(|m| m.split_whitespace().last() == Some("auto") && m.contains("auto"))
        || css.get("margin-left").is_some_and(|m| m == "auto")
}

fn width_of(node: &Handle, css: &Css) -> Option<f32> {
    css.get("max-width")
        .and_then(parse_px)
        .or_else(|| css.get("width").and_then(parse_px))
        .or_else(|| attr(node, "width").as_deref().and_then(parse_px))
}

fn safe_link(href: &str) -> Option<Arc<str>> {
    let h = href.trim();
    let lower = h.to_ascii_lowercase();
    ["http://", "https://", "mailto:", "tel:"].iter().any(|p| lower.starts_with(p)).then(|| Arc::from(h))
}

// --- conversion -----------------------------------------------------------------------------------

const SKIP: [&str; 14] =
    ["script", "style", "head", "title", "meta", "link", "noscript", "template", "iframe", "object", "embed", "applet", "svg", "canvas"];

const BLOCK_CONTAINERS: [&str; 33] = [
    "div", "section", "article", "header", "footer", "main", "nav", "aside", "address", "figure", "figcaption", "center", "details",
    "summary", "dl", "dt", "dd", "form", "fieldset", "legend", "hgroup", "body", "html", "li", "tr", "td", "th", "tbody", "thead",
    "tfoot", "caption", "colgroup", "menu",
];

fn walk_children(node: &Handle, ctx: &Ctx, sink: &mut Sink) {
    for child in children(node) {
        convert(&child, ctx, sink);
    }
}

/// Converts a node's children into a standalone block list.
fn sub_blocks(node: &Handle, ctx: &Ctx) -> Vec<Block> {
    let mut inner = Sink::default();
    walk_children(node, ctx, &mut inner);
    inner.flush(ctx, false);
    inner.blocks
}

fn convert(node: &Handle, ctx: &Ctx, sink: &mut Sink) {
    let tag = match &node.data {
        NodeData::Text { contents } => {
            sink.push_text(&contents.borrow(), ctx);
            return;
        }
        NodeData::Element { .. } => tag_of(node).unwrap_or_default(),
        NodeData::Document => {
            walk_children(node, ctx, sink);
            return;
        }
        _ => return,
    };
    if SKIP.contains(&tag.as_str()) {
        return;
    }
    let css = Css::of(node);
    if is_hidden(node, &css) {
        return;
    }
    let mut ctx2 = ctx.clone();
    apply_inline_style(&tag, node, &css, &mut ctx2);
    ctx2.align = align_of(node, &css, ctx.align);

    match tag.as_str() {
        "br" => sink.push_break(ctx),
        "img" => {
            let (w, h) = (
                css.get("width").and_then(parse_px).or_else(|| attr(node, "width").as_deref().and_then(parse_px)),
                css.get("height").and_then(parse_px).or_else(|| attr(node, "height").as_deref().and_then(parse_px)),
            );
            let zero = |v: Option<f32>| v.is_some_and(|v| v <= 1.0);
            let explicit_zero = attr(node, "width").is_some_and(|v| v.trim() == "0") || attr(node, "height").is_some_and(|v| v.trim() == "0");
            // 1x1 tracking pixels are not content.
            if zero(w) && zero(h) || explicit_zero {
                return;
            }
            let Some(src) = attr(node, "src").filter(|s| !s.trim().is_empty()) else {
                return;
            };
            sink.flush(ctx, false);
            sink.blocks.push(Block::Image(ImageRef { src, alt: attr(node, "alt").unwrap_or_default(), width: w, height: h }));
        }
        "hr" => {
            sink.flush(ctx, false);
            sink.blocks.push(Block::Rule);
        }
        "p" => {
            sink.flush(ctx, false);
            walk_children(node, &ctx2, sink);
            sink.flush(&ctx2, true);
        }
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            sink.flush(ctx, false);
            let level = tag.as_bytes()[1] - b'0';
            for block in sub_blocks(node, &ctx2) {
                sink.blocks.push(match block {
                    Block::Paragraph(mut para) => {
                        para.spaced = true;
                        Block::Heading { level, para }
                    }
                    other => other,
                });
            }
        }
        "ul" | "ol" => {
            sink.flush(ctx, false);
            let start = attr(node, "start").and_then(|s| s.trim().parse().ok()).unwrap_or(1);
            let items: Vec<Vec<Block>> = children(node)
                .iter()
                .filter(|c| tag_of(c).as_deref() == Some("li"))
                .map(|li| sub_blocks(li, &ctx2))
                .filter(|b| !b.is_empty())
                .collect();
            if !items.is_empty() {
                sink.blocks.push(Block::List { ordered: tag == "ol", start, items });
            }
        }
        "blockquote" => {
            sink.flush(ctx, false);
            let inner = sub_blocks(node, &ctx2);
            if !inner.is_empty() {
                sink.blocks.push(Block::Quote(inner));
            }
        }
        "pre" => {
            sink.flush(ctx, false);
            let mut text = String::new();
            collect_pre_text(node, &mut text);
            let text = text.strip_prefix('\n').unwrap_or(&text).trim_end().to_string();
            if !text.is_empty() {
                sink.blocks.push(Block::Pre(text));
            }
        }
        "table" => {
            sink.flush(ctx, false);
            if let Some(block) = convert_table(node, &css, &ctx2) {
                sink.blocks.push(block);
            }
        }
        t if BLOCK_CONTAINERS.contains(&t) => {
            sink.flush(ctx, false);
            let bg = background_of(node, &css);
            let max_width = if t == "div" { width_of(node, &css) } else { None };
            let center = t == "center" || (t == "div" && margin_auto(&css));
            if bg.is_some() || max_width.is_some() || center {
                let blocks = sub_blocks(node, &ctx2);
                if !blocks.is_empty() {
                    sink.blocks.push(Block::Group { bg, max_width, center, blocks });
                }
            } else {
                walk_children(node, &ctx2, sink);
                sink.flush(&ctx2, false);
            }
        }
        _ => walk_children(node, &ctx2, sink),
    }
}

fn apply_inline_style(tag: &str, node: &Handle, css: &Css, ctx: &mut Ctx) {
    let s = &mut ctx.style;
    match tag {
        "b" | "strong" | "th" => s.bold = true,
        "i" | "em" | "cite" | "dfn" | "var" => s.italic = true,
        "u" | "ins" => s.underline = true,
        "s" | "strike" | "del" => s.strike = true,
        "code" | "kbd" | "samp" | "tt" => s.code = true,
        "a" => {
            if let Some(link) = attr(node, "href").as_deref().and_then(safe_link) {
                s.link = Some(link);
                s.underline = true;
            }
        }
        "font" => {
            if let Some(c) = attr(node, "color").as_deref().and_then(parse_color) {
                s.color = Some(c);
            }
        }
        _ => {}
    }
    if let Some(c) = css.get("color").and_then(parse_color) {
        s.color = Some(c);
    }
    if let Some(w) = css.get("font-weight") {
        let w = w.to_ascii_lowercase();
        s.bold = matches!(w.as_str(), "bold" | "bolder") || w.parse::<u32>().is_ok_and(|n| n >= 600);
    }
    if let Some(v) = css.get("font-style") {
        s.italic = v.eq_ignore_ascii_case("italic") || v.eq_ignore_ascii_case("oblique");
    }
    if let Some(d) = css.get("text-decoration").or_else(|| css.get("text-decoration-line")) {
        let d = d.to_ascii_lowercase();
        if d.contains("underline") {
            s.underline = true;
        }
        if d.contains("line-through") {
            s.strike = true;
        }
        if d.contains("none") && tag == "a" {
            s.underline = false;
        }
    }
    if let Some(ws) = css.get("white-space")
        && (ws.eq_ignore_ascii_case("pre") || ws.eq_ignore_ascii_case("pre-wrap"))
    {
        ctx.preserve = true;
    }
}

fn collect_pre_text(node: &Handle, out: &mut String) {
    for child in children(node) {
        match &child.data {
            NodeData::Text { contents } => out.push_str(&contents.borrow()),
            NodeData::Element { .. } => {
                if tag_of(&child).as_deref() == Some("br") {
                    out.push('\n');
                } else if !SKIP.contains(&tag_of(&child).unwrap_or_default().as_str()) {
                    collect_pre_text(&child, out);
                }
            }
            _ => {}
        }
    }
}

fn collect_rows(node: &Handle, rows: &mut Vec<Handle>) {
    for child in children(node) {
        match tag_of(&child).as_deref() {
            Some("tr") => rows.push(child),
            Some("thead" | "tbody" | "tfoot") => collect_rows(&child, rows),
            _ => {}
        }
    }
}

fn convert_table(node: &Handle, css: &Css, ctx: &Ctx) -> Option<Block> {
    let mut row_nodes = Vec::new();
    collect_rows(node, &mut row_nodes);
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    for tr in row_nodes {
        let tr_css = Css::of(&tr);
        if is_hidden(&tr, &tr_css) {
            continue;
        }
        let row_bg = background_of(&tr, &tr_css);
        let mut cells = Vec::new();
        for td in children(&tr) {
            let Some(tag) = tag_of(&td).filter(|t| t == "td" || t == "th") else { continue };
            let td_css = Css::of(&td);
            if is_hidden(&td, &td_css) {
                continue;
            }
            let mut cctx = ctx.clone();
            apply_inline_style(&tag, &td, &td_css, &mut cctx);
            cctx.align = align_of(&td, &td_css, ctx.align);
            cells.push(Cell {
                blocks: sub_blocks(&td, &cctx),
                bg: background_of(&td, &td_css).or(row_bg),
                width: td_css.get("width").and_then(parse_px).or_else(|| attr(&td, "width").as_deref().and_then(parse_px)),
                align: cctx.align,
            });
        }
        if cells.iter().any(|c| !c.blocks.is_empty()) {
            rows.push(cells);
        }
    }
    if rows.is_empty() {
        return None;
    }
    let bg = background_of(node, css);
    let max_width = width_of(node, css);
    let center = attr(node, "align").is_some_and(|a| a.eq_ignore_ascii_case("center")) || margin_auto(css);
    if rows.len() == 1 && rows[0].len() == 1 {
        let cell = rows.remove(0).remove(0);
        return Some(Block::Group { bg: cell.bg.or(bg), max_width, center, blocks: cell.blocks });
    }
    Some(Block::Table(Table { rows, bg, max_width, center }))
}
