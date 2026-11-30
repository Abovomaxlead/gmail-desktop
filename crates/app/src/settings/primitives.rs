//! Shared building blocks of the Settings screen (port of `settings/primitives.tsx` and the control
//! styles of the TS tabs): `row`/`heading`, the switch `toggle`, the account avatar, pill buttons, the
//! `segmented` control, the preview radio group and a hand-rolled `select` dropdown. Controls are
//! generic over the view `V` that renders them: every option carries a [`Handler`] run on that view.

use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::icon_data as ic;
use crate::theme::{Palette, u};
use crate::views::widgets::{CheckState, checkbox, icon, menu_surface};

/// What a control does on the view that rendered it.
pub type Handler<V> = Rc<dyn Fn(&mut V, &mut Window, &mut Context<V>)>;

/// Wraps a closure as a [`Handler`].
pub fn handler<V: 'static>(f: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static) -> Handler<V> {
    Rc::new(f)
}

/// The six avatar colour swatches (the four accents plus yellow and teal), 0xRRGGBB.
pub const ACCOUNT_SWATCHES: [u32; 6] = [0x0b57d0, 0xd93025, 0x188038, 0xf9ab00, 0x8430ce, 0x12a4af];

/// `#rrggbb` as stored on `AccountRow.color`.
pub fn swatch_hex(rgb: u32) -> String {
    format!("#{rgb:06x}")
}

/// Parses `#rrggbb`.
pub fn parse_hex(color: &str) -> Option<u32> {
    let s = color.strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    u32::from_str_radix(s, 16).ok()
}

pub fn name_from_email(email: &str) -> &str {
    email.split('@').next().unwrap_or(email)
}

fn grey_track() -> Hsla {
    rgb(0xbdc1c6).into()
}

/// Uppercase small section title (`SectionHeading`).
pub fn heading(text: impl Into<String>, p: Palette) -> Div {
    div().mt(u(20.0)).mb(u(2.0)).text_size(u(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.text2).child(text.into().to_uppercase())
}

/// A settings row: title + description on the left, `control` on the right (or stacked below).
pub fn row(title: impl Into<String>, description: impl Into<String>, control: impl IntoElement, stack: bool, p: Palette) -> Div {
    let text = div()
        .flex_1()
        .min_w_0()
        .child(div().text_size(u(14.0)).text_color(p.text1).child(title.into()))
        .child(div().mt(u(2.0)).text_size(u(13.0)).text_color(p.text2).child(description.into()));
    let base = div().flex().py(u(18.0)).border_t_1().border_color(p.hairline);
    if stack {
        base.flex_col().gap(u(10.0)).child(text).child(control)
    } else {
        base.flex_row().items_center().justify_between().gap(u(24.0)).child(text).child(div().flex_none().child(control))
    }
}

/// The 40x22 switch. Callers attach `.on_click(..)`.
pub fn toggle(id: impl Into<ElementId>, on: bool, disabled: bool, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .relative()
        .w(u(40.0))
        .h(u(22.0))
        .rounded(u(11.0))
        .bg(if on { p.accent } else { grey_track() })
        .when(disabled, |d| d.opacity(0.5))
        .when(!disabled, |d| d.cursor_pointer())
        .child(
            div()
                .absolute()
                .top(u(3.0))
                .when(on, |d| d.right(u(3.0)))
                .when(!on, |d| d.left(u(3.0)))
                .size(u(16.0))
                .rounded_full()
                .bg(rgb(0xffffff)),
        )
}

/// Round initial avatar (`AccountAvatar`); `color` is `#rrggbb` or the accent.
pub fn account_avatar(email: &str, color: Option<&str>, size: f32, p: Palette) -> Div {
    let bg: Hsla = color.and_then(parse_hex).map_or(p.accent, |c| rgb(c).into());
    div()
        .size(u(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(bg)
        .text_color(p.on_accent)
        .text_size(u(size * 0.45))
        .font_weight(FontWeight::MEDIUM)
        .child(email.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default())
}

/// Outlined pill button (`pillButtonStyle(false)`); dimmed when `disabled`.
pub fn outline_pill(id: impl Into<ElementId>, label: impl Into<String>, disabled: bool, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(u(6.0))
        .rounded(u(18.0))
        .px(u(18.0))
        .py(u(8.0))
        .text_size(u(13.0))
        .border_1()
        .border_color(p.hairline_strong)
        .bg(p.surface)
        .text_color(p.text1)
        .when(disabled, |d| d.opacity(0.6))
        .when(!disabled, |d| d.cursor_pointer().hover(move |s| s.bg(p.accent_soft)))
        .child(label.into())
}

/// Accent-tinted pill in its "done" state (the default-mail-app button once it is the default).
pub fn done_pill(id: impl Into<ElementId>, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(u(6.0))
        .rounded(u(18.0))
        .px(u(18.0))
        .py(u(8.0))
        .text_size(u(13.0))
        .border_1()
        .border_color(p.accent)
        .bg(p.accent_soft)
        .text_color(p.accent)
}

/// Filled accent pill (`savePillStyle`): the Save buttons. Greyed while `busy`.
pub fn save_pill(id: impl Into<ElementId>, label: impl Into<String>, busy: bool, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .rounded(u(18.0))
        .px(u(22.0))
        .py(u(9.0))
        .text_size(u(13.0))
        .font_weight(FontWeight::MEDIUM)
        .border_1()
        .border_color(p.accent)
        .bg(if busy { p.accent_soft } else { p.accent })
        .text_color(if busy { p.accent } else { p.on_accent })
        .when(busy, |d| d.opacity(0.7))
        .when(!busy, |d| d.cursor_pointer())
        .child(label.into())
}

/// One option of a [`segmented`] control, [`preview_radio_group`] or [`select`].
pub struct Choice<V> {
    pub label: String,
    pub selected: bool,
    /// Thumbnail drawn at the end of a radio row.
    pub preview: Option<AnyElement>,
    pub on_pick: Handler<V>,
}

impl<V> Choice<V> {
    pub fn new(label: impl Into<String>, selected: bool, on_pick: Handler<V>) -> Self {
        Self { label: label.into(), selected, preview: None, on_pick }
    }

    pub fn with_preview(mut self, preview: impl IntoElement) -> Self {
        self.preview = Some(preview.into_any_element());
        self
    }
}

/// Pill-shaped multiple-choice control (`Segmented`).
pub fn segmented<V: 'static>(id: &'static str, choices: Vec<Choice<V>>, p: Palette, cx: &mut Context<V>) -> Div {
    div().flex().flex_row().flex_none().overflow_hidden().rounded_full().border_1().border_color(p.hairline_strong).children(
        choices.into_iter().enumerate().map(|(i, c)| {
            let pick = c.on_pick;
            div()
                .id(SharedString::from(format!("{id}-{i}")))
                .px(u(16.0))
                .py(u(7.0))
                .text_size(u(13.0))
                .cursor_pointer()
                .when(i > 0, |d| d.border_l_1().border_color(p.hairline))
                .bg(if c.selected { p.accent_soft } else { p.surface })
                .text_color(if c.selected { p.accent } else { p.text1 })
                .when(c.selected, |d| d.font_weight(FontWeight::SEMIBOLD))
                .child(c.label)
                .on_click(cx.listener(move |this, _, window, cx| pick(this, window, cx)))
        }),
    )
}

/// Vertical radio group whose rows carry a schematic thumbnail (`PreviewRadioGroup`).
pub fn preview_radio_group<V: 'static>(id: &'static str, choices: Vec<Choice<V>>, p: Palette, cx: &mut Context<V>) -> Div {
    div().flex().flex_col().gap(u(6.0)).flex_none().min_w(u(300.0)).children(choices.into_iter().enumerate().map(|(i, c)| {
        let pick = c.on_pick;
        let checked = c.selected;
        div()
            .id(SharedString::from(format!("{id}-{i}")))
            .flex()
            .flex_row()
            .items_center()
            .gap(u(12.0))
            .w_full()
            .px(u(10.0))
            .py(u(8.0))
            .rounded(u(10.0))
            .border_1()
            .border_color(if checked { p.accent.opacity(0.4) } else { gpui_kit::transparent_black() })
            .bg(if checked { p.accent_soft } else { gpui_kit::transparent_black() })
            .cursor_pointer()
            .when(!checked, |d| d.hover(move |s| s.bg(p.hover)))
            .child(
                div()
                    .size(u(16.0))
                    .flex_none()
                    .relative()
                    .rounded_full()
                    .border_2()
                    .border_color(if checked { p.accent } else { p.hairline_strong })
                    .when(checked, |d| d.child(div().absolute().inset(u(2.0)).rounded_full().bg(p.accent))),
            )
            .child(div().flex_1().text_size(u(13.5)).text_color(p.text1).child(c.label))
            .children(c.preview)
            .on_click(cx.listener(move |this, _, window, cx| pick(this, window, cx)))
    }))
}

/// A checkbox with a trailing/leading label; `on_toggle` runs on click.
pub fn check_row<V: 'static>(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    checked: bool,
    on_toggle: Handler<V>,
    p: Palette,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap(u(8.0))
        .cursor_pointer()
        .text_size(u(13.0))
        .text_color(p.text1)
        .child(checkbox(if checked { CheckState::Checked } else { CheckState::Unchecked }, p))
        .child(label.into())
        .on_click(cx.listener(move |this, _, window, cx| on_toggle(this, window, cx)))
}

/// Open/close bookkeeping of the [`select`] dropdowns of one view.
#[derive(Default)]
pub struct SelectState {
    open: Option<SharedString>,
    /// Set by the menu's click-away handler so the trigger press that closed it does not reopen it.
    closing: Option<SharedString>,
}

impl SelectState {
    pub fn is_open(&self, id: &str) -> bool {
        self.open.as_deref() == Some(id)
    }

    /// Call at the start of every render of the owning view.
    pub fn begin_frame(&mut self) {
        self.closing = None;
    }

    pub fn close(&mut self) {
        self.open = None;
    }
}

/// A view that owns [`select`] dropdowns.
pub trait SelectHost: Sized + 'static {
    fn select_state(&mut self) -> &mut SelectState;
}

/// A dropdown: bordered trigger showing `current` and a floating list of `choices`.
pub fn select<V: SelectHost>(
    id: impl Into<SharedString>,
    is_open: bool,
    current: String,
    choices: Vec<Choice<V>>,
    align_right: bool,
    p: Palette,
    cx: &mut Context<V>,
) -> Div {
    let id: SharedString = id.into();
    let trigger = div()
        .id(id.clone())
        .flex()
        .flex_row()
        .items_center()
        .gap(u(8.0))
        .rounded(u(8.0))
        .border_1()
        .border_color(p.hairline_strong)
        .bg(p.surface)
        .px(u(12.0))
        .py(u(8.0))
        .text_size(u(13.0))
        .text_color(p.text1)
        .cursor_pointer()
        .child(div().truncate().child(current))
        .child(icon(ic::CHEVRON_DOWN, 16.0).text_color(p.text2))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener({
                let id = id.clone();
                move |this, _, _, cx| {
                    let s = this.select_state();
                    if s.closing.as_ref() == Some(&id) {
                        s.closing = None;
                        return;
                    }
                    s.open = if s.open.as_ref() == Some(&id) { None } else { Some(id.clone()) };
                    cx.notify();
                }
            }),
        );
    let menu = is_open.then(|| {
        let item_id = id.clone();
        let items = choices.into_iter().enumerate().map(|(i, c)| {
            let pick = c.on_pick;
            div()
                .id(SharedString::from(format!("{item_id}-opt-{i}")))
                .px(u(14.0))
                .py(u(8.0))
                .text_size(u(13.0))
                .cursor_pointer()
                .whitespace_nowrap()
                .text_color(if c.selected { p.accent } else { p.text1 })
                .bg(if c.selected { p.accent_soft } else { gpui_kit::transparent_black() })
                .hover(move |s| s.bg(p.surface_raised))
                .child(c.label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.select_state().close();
                    pick(this, window, cx);
                    cx.notify();
                }))
        });
        deferred(
            menu_surface(p)
                .absolute()
                .top(u(40.0))
                .when(align_right, |d| d.right_0())
                .when(!align_right, |d| d.left_0())
                .min_w(u(180.0))
                .py(u(4.0))
                .on_mouse_down_out(cx.listener({
                    let id = id.clone();
                    move |this, _, _, cx| {
                        let s = this.select_state();
                        if s.open.as_ref() == Some(&id) {
                            s.open = None;
                            s.closing = Some(id.clone());
                            cx.notify();
                        }
                    }
                }))
                .children(items),
        )
        .with_priority(5)
    });
    div().relative().flex_none().child(trigger).children(menu)
}

/// Turns a [`Handler`] into a click listener for `.on_click(..)`.
pub fn on_click_handler<V: 'static>(h: Handler<V>, cx: &mut Context<V>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |this, _, window, cx| h(this, window, cx))
}
