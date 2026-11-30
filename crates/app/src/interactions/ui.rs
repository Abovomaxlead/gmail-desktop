//! Small building blocks shared by the menus and modals of this module: the dimmed scrim, the modal
//! card, text/primary buttons and the text input wrapper. All colours come from the shell [`Palette`].

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::{Palette, u};

/// Full-window layer that swallows mouse input. `dim` paints the 40% black backdrop of modals.
pub fn scrim(id: &'static str, dim: bool) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .when(dim, |d| d.bg(hsla(0.0, 0.0, 0.0, 0.4)))
}

/// A centred modal card of `width` design pixels.
pub fn modal_card(p: Palette, width: f32) -> Div {
    div()
        .w(u(width))
        .max_w(relative(0.95))
        .max_h(relative(0.85))
        .flex()
        .flex_col()
        .rounded(u(16.0))
        .bg(p.surface_raised)
        .text_color(p.text1)
        .shadow_lg()
        .occlude()
}

/// Positions `card` in the middle of the window.
pub fn centered(card: impl IntoElement) -> Div {
    div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(card)
}

/// Filled accent button.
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
        .when(!enabled, |d| d.opacity(0.5))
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

/// The shared single-line text field look.
pub fn text_field(state: &Entity<InputState>) -> Input {
    Input::new(state)
}
