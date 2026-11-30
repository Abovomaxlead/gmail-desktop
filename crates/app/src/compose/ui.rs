//! Small building blocks shared by the composer views: toolbar buttons, menu rows and surfaces, modal
//! scrim/card, avatar (initials, optional photo) and field rows. Colours come from the shell
//! [`Palette`], sizes are design pixels through [`u`].

use std::sync::Arc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::icon_data as ic;
use crate::theme::{Palette, u};
use crate::views::widgets::icon;

/// Full-window layer that swallows mouse input; `dim` paints the modal backdrop.
pub fn scrim(id: &'static str, dim: bool) -> Stateful<Div> {
    div().id(id).absolute().top_0().left_0().size_full().occlude().when(dim, |d| d.bg(hsla(0.0, 0.0, 0.0, 0.4)))
}

/// A modal card of `width` design pixels.
pub fn modal_card(p: Palette, width: f32) -> Div {
    div()
        .w(u(width))
        .max_w(relative(0.92))
        .max_h(relative(0.82))
        .flex()
        .flex_col()
        .rounded(u(8.0))
        .border_1()
        .border_color(p.hairline_strong)
        .bg(p.surface)
        .text_color(p.text1)
        .shadow_lg()
        .occlude()
}

/// Positions `card` in the middle of the window.
pub fn centered(card: impl IntoElement) -> Div {
    div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(card)
}

/// A header with a title and a close button (the shell of every composer modal).
pub fn modal_header(title: String, close_tip: String, p: Palette) -> (Div, Stateful<Div>) {
    let close = tool_button("modal-close", ic::CLOSE, 28.0, 18.0, p).tooltip(crate::views::widgets::tooltip(close_tip));
    (
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .px(u(16.0))
            .py(u(10.0))
            .border_b_1()
            .border_color(p.hairline)
            .child(div().text_size(u(16.0)).font_weight(FontWeight::MEDIUM).child(title)),
        close,
    )
}

/// A round icon button of `size` with a `glyph`-sized icon; callers add the click handler.
pub fn tool_button(id: impl Into<ElementId>, path: &'static str, size: f32, glyph: f32, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .size(u(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .text_color(p.text2)
        .hover(move |s| s.bg(p.hover))
        .child(icon(path, glyph).text_color(p.text2))
}

/// A square-ish formatting button (toolbar row), highlighted while `active`.
pub fn fmt_button(id: impl Into<ElementId>, path: &'static str, active: bool, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .size(u(32.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(u(4.0))
        .cursor_pointer()
        .text_color(if active { p.text1 } else { p.text2 })
        .when(active, |d| d.bg(p.hover))
        .hover(move |s| s.bg(p.hover))
        .child(icon(path, 17.0).text_color(if active { p.text1 } else { p.text2 }))
}

/// A menu surface (rounded, bordered, shadowed); callers position it and wrap it in `deferred`.
pub fn menu_surface(p: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(u(8.0))
        .border_1()
        .border_color(p.hairline_strong)
        .bg(p.surface)
        .shadow_lg()
        .occlude()
}

/// One row of a menu: optional icon, label, trailing check.
pub fn menu_item(id: impl Into<ElementId>, glyph: Option<&'static str>, label: String, checked: bool, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap(u(12.0))
        .px(u(16.0))
        .py(u(8.0))
        .text_size(u(14.0))
        .text_color(p.text1)
        .cursor_pointer()
        .hover(move |s| s.bg(p.hover))
        .when_some(glyph, |d, g| d.child(icon(g, 17.0).text_color(p.text2)))
        .child(div().flex_1().min_w_0().truncate().child(label))
        .when(checked, |d| d.child(icon(ic::CHECK, 16.0).text_color(p.accent)))
}

/// Filled accent pill (Send, Insert, Apply).
pub fn primary_button(id: impl Into<ElementId>, label: String, enabled: bool, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px(u(16.0))
        .py(u(6.0))
        .rounded_full()
        .text_size(u(13.0))
        .font_weight(FontWeight::MEDIUM)
        .bg(p.accent)
        .text_color(p.on_accent)
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.opacity(0.9)))
        .when(!enabled, |d| d.opacity(0.4))
        .child(label)
}

/// Borderless text button.
pub fn text_button(id: impl Into<ElementId>, label: String, color: Hsla, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px(u(12.0))
        .py(u(6.0))
        .rounded_full()
        .text_size(u(13.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .cursor_pointer()
        .hover(move |s| s.bg(p.hover))
        .child(label)
}

/// `#rrggbb` to a gpui colour value.
pub fn hex_rgb(hex: &str) -> u32 {
    u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0x0b57d0)
}

/// Round avatar: the photo when decoded, otherwise the initial on the sender's hash colour.
pub fn avatar(size: f32, key: &str, initial: String, photo: Option<Arc<Image>>) -> Div {
    let color = hex_rgb(gn_core::hash_color::hash_color(key));
    let base = div().size(u(size)).flex_none().flex().items_center().justify_center().rounded_full().overflow_hidden();
    match photo {
        Some(image) => base.child(img(ImageSource::Image(image)).size_full().object_fit(ObjectFit::Cover)),
        None => base.bg(rgb(color)).text_color(rgb(0xffffff)).text_size(u(size * 0.42)).child(initial),
    }
}
