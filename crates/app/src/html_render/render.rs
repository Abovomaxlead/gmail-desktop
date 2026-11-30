//! Native mail-body renderer, part 2: lays a parsed [`Document`] out as gpui elements. Paragraphs are
//! `StyledText` with per-run highlights; links are `InteractiveText` click ranges; images come from a
//! per-message slot map the reader fills (`cid:` attachments, data URIs, policy-gated remote images).
//! Bodies always render dark-on-white (like the iframe they replace) so sender colours stay legible in
//! the dark theme.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Align, Block, Document, ImageRef, Para, Table};
use crate::theme::u;

/// Load state of one `<img>` source.
#[derive(Clone)]
pub enum ImageSlot {
    Loading,
    Ready(Arc<Image>),
    Failed,
    /// Remote image withheld by the load-remote-images policy.
    Blocked,
}

pub type LinkHandler = Rc<dyn Fn(&str, &mut Window, &mut App)>;

pub struct RenderEnv<'a> {
    pub images: &'a HashMap<String, ImageSlot>,
    pub on_link: LinkHandler,
    /// Unique element-id prefix (one per message).
    pub id: SharedString,
    pub link_color: Hsla,
    counter: Cell<usize>,
}

impl<'a> RenderEnv<'a> {
    pub fn new(images: &'a HashMap<String, ImageSlot>, on_link: LinkHandler, id: impl Into<SharedString>, link_color: Hsla) -> Self {
        Self { images, on_link, id: id.into(), link_color, counter: Cell::new(0) }
    }

    fn next_id(&self) -> ElementId {
        let n = self.counter.get();
        self.counter.set(n + 1);
        ElementId::Name(format!("{}-{n}", self.id).into())
    }
}

const TEXT: u32 = 0x202124;
const MUTED: u32 = 0x5f6368;
const RULE: u32 = 0xdadce0;
const CODE_BG: u32 = 0xf1f3f4;
const BASE_SIZE: f32 = 14.0;

/// Sniffs an image format from its leading bytes.
pub fn sniff_format(bytes: &[u8]) -> Option<ImageFormat> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some(ImageFormat::Png),
        [0xff, 0xd8, 0xff, ..] => Some(ImageFormat::Jpeg),
        [b'G', b'I', b'F', b'8', ..] => Some(ImageFormat::Gif),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some(ImageFormat::Webp),
        [b'B', b'M', ..] => Some(ImageFormat::Bmp),
        _ if bytes.iter().take(512).collect::<Vec<_>>().windows(4).any(|w| w == [&b'<', &b's', &b'v', &b'g']) => Some(ImageFormat::Svg),
        _ => None,
    }
}

/// Wraps raw image bytes for gpui; `None` when the format is not recognised.
pub fn image_from_bytes(bytes: Vec<u8>) -> Option<Arc<Image>> {
    let format = sniff_format(&bytes)?;
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

/// Decodes a `data:image/...;base64,...` URI.
pub fn decode_data_uri(uri: &str) -> Option<Vec<u8>> {
    use base64::Engine as _;
    let (head, payload) = uri.split_once(',')?;
    if !head.to_ascii_lowercase().contains(";base64") {
        return None;
    }
    let cleaned: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
    base64::engine::general_purpose::STANDARD.decode(cleaned.as_bytes()).ok()
}

pub fn render_document(doc: &Document, env: &RenderEnv) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .text_size(u(BASE_SIZE))
        .line_height(relative(1.65))
        .text_color(rgb(TEXT))
        .children(render_blocks(&doc.blocks, env))
        .into_any_element()
}

fn render_blocks(blocks: &[Block], env: &RenderEnv) -> Vec<AnyElement> {
    blocks.iter().map(|b| render_block(b, env)).collect()
}

fn column(children: Vec<AnyElement>) -> Div {
    div().flex().flex_col().min_w_0().children(children)
}

fn render_block(block: &Block, env: &RenderEnv) -> AnyElement {
    match block {
        Block::Paragraph(p) => render_para(p, env, None, false),
        Block::Heading { level, para } => {
            let size = match level {
                1 => 24.0,
                2 => 20.0,
                3 => 17.0,
                4 => 15.0,
                _ => BASE_SIZE,
            };
            render_para(para, env, Some(size), true)
        }
        Block::List { ordered, start, items } => div()
            .flex()
            .flex_col()
            .gap(u(4.0))
            .mb(u(12.0))
            .pl(u(8.0))
            .children(items.iter().enumerate().map(|(n, item)| {
                let marker = if *ordered { format!("{}.", *start as usize + n) } else { "•".to_string() };
                div()
                    .flex()
                    .flex_row()
                    .gap(u(8.0))
                    .child(div().w(u(24.0)).flex_none().text_right().child(marker))
                    .child(column(render_blocks(item, env)).flex_1())
            }))
            .into_any_element(),
        Block::Quote(inner) => column(render_blocks(inner, env))
            .border_l_2()
            .border_color(rgb(RULE))
            .pl(u(12.0))
            .my(u(8.0))
            .text_color(rgb(MUTED))
            .into_any_element(),
        Block::Pre(text) => div()
            .font_family("Consolas")
            .text_size(u(13.0))
            .bg(rgb(CODE_BG))
            .rounded(u(6.0))
            .p(u(10.0))
            .mb(u(12.0))
            .child(text.clone())
            .into_any_element(),
        Block::Rule => div().h(px(1.0)).w_full().bg(rgb(RULE)).my(u(12.0)).into_any_element(),
        Block::Image(image) => render_image(image, env),
        Block::Table(table) => render_table(table, env),
        Block::Group { bg, max_width, center, blocks } => column(render_blocks(blocks, env))
            .w_full()
            .when_some(*bg, |d, c| d.bg(rgb(c)))
            .when_some(*max_width, |d, w| d.max_w(u(w)))
            .when(*center, |d| d.mx_auto())
            .into_any_element(),
    }
}

fn render_table(table: &Table, env: &RenderEnv) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .when_some(table.bg, |d, c| d.bg(rgb(c)))
        .when_some(table.max_width, |d, w| d.max_w(u(w)))
        .when(table.center, |d| d.mx_auto())
        .children(table.rows.iter().map(|row| {
            div().flex().flex_row().w_full().items_start().children(row.iter().map(|cell| {
                column(render_blocks(&cell.blocks, env))
                    .when_some(cell.bg, |d, c| d.bg(rgb(c)))
                    .map(|d| match cell.width {
                        Some(w) => d.w(u(w)),
                        None => d.flex_1(),
                    })
                    .map(|d| match cell.align {
                        Align::Center => d.items_center().text_center(),
                        Align::End => d.items_end().text_right(),
                        Align::Start => d,
                    })
            }))
        }))
        .into_any_element()
}

fn render_image(image: &ImageRef, env: &RenderEnv) -> AnyElement {
    let alt = |text: &str| -> AnyElement {
        if text.is_empty() {
            div().into_any_element()
        } else {
            div().text_color(rgb(MUTED)).text_size(u(13.0)).child(format!("[{text}]")).into_any_element()
        }
    };
    match env.images.get(&image.src) {
        Some(ImageSlot::Ready(data)) => {
            let el = img(ImageSource::Image(data.clone())).max_w_full();
            match (image.width, image.height) {
                (Some(w), _) => el.w(u(w)),
                (None, Some(h)) => el.h(u(h)),
                (None, None) => el,
            }
            .into_any_element()
        }
        Some(ImageSlot::Loading) => div()
            .w(u(image.width.unwrap_or(48.0)))
            .h(u(image.height.unwrap_or(24.0)))
            .rounded(u(4.0))
            .bg(rgb(CODE_BG))
            .into_any_element(),
        Some(ImageSlot::Failed | ImageSlot::Blocked) | None => alt(&image.alt),
    }
}

fn highlight(run: &super::Run, env: &RenderEnv) -> HighlightStyle {
    let s = &run.style;
    let mut h = HighlightStyle::default();
    if s.bold {
        h.font_weight = Some(FontWeight::BOLD);
    }
    if s.italic {
        h.font_style = Some(FontStyle::Italic);
    }
    if s.underline {
        h.underline = Some(UnderlineStyle { thickness: px(1.0), color: None, wavy: false });
    }
    if s.strike {
        h.strikethrough = Some(StrikethroughStyle { thickness: px(1.0), color: None });
    }
    if s.code {
        h.background_color = Some(rgb(CODE_BG).into());
    }
    h.color = match (s.color, &s.link) {
        (Some(c), _) => Some(rgb(c).into()),
        (None, Some(_)) => Some(env.link_color),
        (None, None) => None,
    };
    h
}

fn render_para(p: &Para, env: &RenderEnv, size: Option<f32>, bold: bool) -> AnyElement {
    let mut text = String::new();
    let mut highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
    let mut link_ranges = Vec::new();
    let mut urls: Vec<Arc<str>> = Vec::new();
    for run in &p.runs {
        if run.text.is_empty() {
            continue;
        }
        let start = text.len();
        text.push_str(&run.text);
        let range = start..text.len();
        let mut h = highlight(run, env);
        if bold {
            h.font_weight = Some(FontWeight::BOLD);
        }
        highlights.push((range.clone(), h));
        if let Some(url) = &run.style.link {
            link_ranges.push(range);
            urls.push(url.clone());
        }
    }
    let line = size.unwrap_or(BASE_SIZE) * 1.65;
    let container = div()
        .min_w_0()
        .when_some(size, |d, s| d.text_size(u(s)))
        .when(p.spaced, |d| d.mb(u(if size.is_some() { 12.0 } else { 16.0 })))
        .map(|d| match p.align {
            Align::Center => d.text_center(),
            Align::End => d.text_right(),
            Align::Start => d,
        });
    if text.is_empty() {
        return container.h(u(line)).into_any_element();
    }
    let styled = StyledText::new(text).with_highlights(highlights);
    if link_ranges.is_empty() {
        return container.child(styled).into_any_element();
    }
    let on_link = env.on_link.clone();
    container
        .child(InteractiveText::new(env.next_id(), styled).on_click(link_ranges, move |ix, window, cx| {
            if let Some(url) = urls.get(ix) {
                on_link(url, window, cx);
            }
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn sniffs_formats_from_magic_bytes() {
        assert_eq!(sniff_format(&[0x89, b'P', b'N', b'G', 0, 0]), Some(ImageFormat::Png));
        assert_eq!(sniff_format(&[0xff, 0xd8, 0xff, 0xe0]), Some(ImageFormat::Jpeg));
        assert_eq!(sniff_format(b"GIF89a..."), Some(ImageFormat::Gif));
        assert_eq!(sniff_format(b"RIFF\0\0\0\0WEBPVP8 "), Some(ImageFormat::Webp));
        assert_eq!(sniff_format(b"<?xml version='1.0'?><svg xmlns='x'/>"), Some(ImageFormat::Svg));
        assert_eq!(sniff_format(b"<html>nope"), None);
        assert_eq!(sniff_format(b""), None);
    }

    #[test]
    fn decodes_base64_data_uris_only() {
        assert_eq!(decode_data_uri("data:image/png;base64,aGk="), Some(b"hi".to_vec()));
        assert_eq!(decode_data_uri("data:image/png;base64,aG\nk="), Some(b"hi".to_vec()));
        assert_eq!(decode_data_uri("data:image/svg+xml,<svg/>"), None);
        assert_eq!(decode_data_uri("data:image/png;base64,***"), None);
    }
}
