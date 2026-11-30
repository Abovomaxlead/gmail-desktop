//! Native mail-body renderer, part 1: the parser. Turns (sanitised) mail HTML or plain text into a small
//! block/inline tree ([`Document`]) that [`render`] then lays out as gpui elements, so message bodies
//! need no webview. The tree is deliberately tiny: paragraphs with styled runs (bold/italic/underline/
//! strike/colour/links), headings, lists, quotes, `pre`, rules, images, groups and simple tables.
//!
//! Scripts, styles, `<head>` content, hidden elements (`display:none`, `hidden`, `mso-hide`) and
//! anything else that is not content are dropped at parse time. CSS is honoured only through a handful
//! of inline properties (colour, background, weight, style, decoration, alignment, width).

mod parse;
pub mod render;
pub mod temp_file;

pub use parse::{parse_html, parse_text};

use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// Inline formatting of a text run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    /// 0xRRGGBB.
    pub color: Option<u32>,
    /// Target of the enclosing `<a href>` (only http/https/mailto/tel are kept).
    pub link: Option<Arc<str>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub style: Style,
}

/// A paragraph-like inline flow.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Para {
    pub runs: Vec<Run>,
    pub align: Align,
    /// Keep the run text's whitespace and newlines (plain-text bodies).
    pub preserve: bool,
    /// `<p>` and headings leave a gap below; bare `<div>` text does not.
    pub spaced: bool,
}

impl Para {
    /// The paragraph's text with all runs concatenated.
    pub fn text(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImageRef {
    pub src: String,
    pub alt: String,
    pub width: Option<f32>,
    pub height: Option<f32>,
}

/// Where an `<img src>` points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageSrc<'a> {
    /// `cid:` reference to an attachment of the same message.
    Cid(&'a str),
    /// `data:image/...;base64,` payload, decoded locally (no network).
    Data(&'a str),
    /// A remote `http(s)` image, subject to the load-remote-images policy.
    Remote(&'a str),
    /// Anything else (`javascript:`, `file:`, relative paths): never loaded.
    Unsupported,
}

impl ImageRef {
    pub fn kind(&self) -> ImageSrc<'_> {
        classify_src(&self.src)
    }
}

pub fn classify_src(src: &str) -> ImageSrc<'_> {
    let s = src.trim();
    let lower = s.get(..16).unwrap_or(s).to_ascii_lowercase();
    if lower.starts_with("cid:") {
        ImageSrc::Cid(&s[4..])
    } else if lower.starts_with("data:image/") {
        ImageSrc::Data(s)
    } else if lower.starts_with("http://") || lower.starts_with("https://") {
        ImageSrc::Remote(s)
    } else {
        ImageSrc::Unsupported
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cell {
    pub blocks: Vec<Block>,
    pub bg: Option<u32>,
    pub width: Option<f32>,
    pub align: Align,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    pub rows: Vec<Vec<Cell>>,
    pub bg: Option<u32>,
    pub max_width: Option<f32>,
    pub center: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Paragraph(Para),
    Heading { level: u8, para: Para },
    List { ordered: bool, start: u32, items: Vec<Vec<Block>> },
    Quote(Vec<Block>),
    Pre(String),
    Rule,
    Table(Table),
    Image(ImageRef),
    /// A `<div>`/single-cell table that needs its own box (background, width cap, centring).
    Group { bg: Option<u32>, max_width: Option<f32>, center: bool, blocks: Vec<Block> },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Document {
    pub blocks: Vec<Block>,
}

impl Document {
    /// Every `<img>` in the document, in order.
    pub fn images(&self) -> Vec<&ImageRef> {
        fn walk<'a>(blocks: &'a [Block], out: &mut Vec<&'a ImageRef>) {
            for b in blocks {
                match b {
                    Block::Image(i) => out.push(i),
                    Block::List { items, .. } => items.iter().for_each(|i| walk(i, out)),
                    Block::Quote(c) | Block::Group { blocks: c, .. } => walk(c, out),
                    Block::Table(t) => t.rows.iter().flatten().for_each(|c| walk(&c.blocks, out)),
                    Block::Paragraph(_) | Block::Heading { .. } | Block::Pre(_) | Block::Rule => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.blocks, &mut out);
        out
    }

    /// All visible text, one line per block (used for "copy text" and tests).
    pub fn plain_text(&self) -> String {
        fn walk(blocks: &[Block], out: &mut Vec<String>) {
            for b in blocks {
                match b {
                    Block::Paragraph(p) | Block::Heading { para: p, .. } => out.push(p.text()),
                    Block::Pre(s) => out.push(s.clone()),
                    Block::Rule => out.push("---".into()),
                    Block::Image(i) if !i.alt.is_empty() => out.push(format!("[{}]", i.alt)),
                    Block::Image(_) => {}
                    Block::List { ordered, start, items } => {
                        for (n, item) in items.iter().enumerate() {
                            let mut inner = Vec::new();
                            walk(item, &mut inner);
                            let marker = if *ordered { format!("{}.", *start as usize + n) } else { "•".into() };
                            out.push(format!("{marker} {}", inner.join("\n")));
                        }
                    }
                    Block::Quote(c) | Block::Group { blocks: c, .. } => walk(c, out),
                    Block::Table(t) => {
                        for row in &t.rows {
                            let mut cells = Vec::new();
                            for c in row {
                                let mut inner = Vec::new();
                                walk(&c.blocks, &mut inner);
                                cells.push(inner.join(" "));
                            }
                            out.push(cells.join("\t"));
                        }
                    }
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.blocks, &mut out);
        out.join("\n")
    }
}

#[cfg(test)]
mod tests;
