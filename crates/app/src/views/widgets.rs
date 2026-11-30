//! Small shared building blocks for the shell: SVG icons, round icon buttons, the rotating spinner, the
//! indeterminate activity bar, avatars, checkbox squares and pill buttons. All colours come from the
//! [`Palette`]; all sizes are design pixels via [`u`].

use std::time::Duration;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::icon_data as ic;
use crate::theme::{Palette, u};

/// A `currentColor` icon at `size` design pixels; tint with `.text_color(..)`.
pub fn icon(path: &'static str, size: f32) -> Svg {
    svg().path(path).size(u(size)).flex_none()
}

pub fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text: SharedString = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

/// Round icon button (hover tint), `box_size` wide, glyph `glyph` px. Disabled buttons ignore clicks.
pub fn icon_button(id: impl Into<ElementId>, path: &'static str, box_size: f32, glyph: f32, color: Hsla, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .size(u(box_size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .text_color(color)
        .hover(move |s| s.bg(p.hover))
        .child(icon(path, glyph).text_color(color))
}

/// A rotating ring in `color`.
pub fn spinner(id: impl Into<ElementId>, size: f32, color: Hsla) -> impl IntoElement {
    icon(ic::SPINNER, size).text_color(color).with_animation(
        id,
        Animation::new(Duration::from_millis(800)).repeat(),
        |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
    )
}

/// Centred spinner plus a localized line, for a pane that has nothing to show yet.
pub fn loading_block(id: &'static str, label: String, p: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(u(10.0))
        .py(u(80.0))
        .px(u(20.0))
        .text_size(u(14.0))
        .text_color(p.text2)
        .child(spinner(id, 22.0, p.text2))
        .child(label)
}

/// The 2px indeterminate bar under the header. The track is always laid out so content never shifts.
pub fn activity_bar(active: bool, p: Palette) -> Div {
    div().h(px(2.0)).mx(u(8.0)).flex_none().relative().overflow_hidden().rounded_full().when(active, |d| {
        d.child(
            div().absolute().top_0().h_full().w(relative(0.33)).rounded_full().bg(p.accent).with_animation(
                "activity-slide",
                Animation::new(Duration::from_millis(1400)).repeat(),
                |el, delta| el.left(relative(-0.33 + delta * 1.33)),
            ),
        )
    })
}

/// Round avatar with an initial.
pub fn avatar(size: f32, color: u32, initial: String) -> Div {
    div()
        .size(u(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(rgb(color))
        .text_color(rgb(0xffffff))
        .text_size(u(size * 0.5))
        .child(initial)
}

/// The 18px checkbox square used by the toolbar and thread rows.
pub fn checkbox(state: CheckState, p: Palette) -> Div {
    let (border, bg) = match state {
        CheckState::Checked => (p.accent, p.accent),
        _ => (p.text2, p.surface),
    };
    div()
        .size(u(18.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(u(3.0))
        .border_2()
        .border_color(border)
        .bg(bg)
        .map(|d| match state {
            CheckState::Checked => d.child(icon(ic::CHECK, 12.0).text_color(rgb(0xffffff))),
            CheckState::Partial => d.child(icon(ic::DASH, 12.0).text_color(p.accent)),
            CheckState::Unchecked => d,
        })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Unchecked,
    Partial,
    Checked,
}

/// Outlined pill button (`Reply`, `Forward`).
pub fn pill_button(id: impl Into<ElementId>, label: String, glyph: Option<&'static str>, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap(u(8.0))
        .px(u(22.0))
        .py(u(9.0))
        .rounded(u(18.0))
        .border_1()
        .border_color(p.hairline_strong)
        .bg(p.surface)
        .text_size(u(14.0))
        .text_color(p.text1)
        .cursor_pointer()
        .hover(move |s| s.bg(p.accent_soft))
        .when_some(glyph, |d, g| d.child(icon(g, 16.0).text_color(p.accent)))
        .child(label)
}

/// A menu surface: rounded, bordered, shadowed. Callers position it (absolute inside a `relative`
/// parent) and wrap it in `deferred(..)` so it paints above later siblings.
pub fn menu_surface(p: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(u(12.0))
        .border_1()
        .border_color(p.hairline_strong)
        .bg(p.surface)
        .shadow_lg()
        .occlude()
}
