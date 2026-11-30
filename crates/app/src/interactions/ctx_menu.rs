//! The generic context menu (port of `ContextMenu.tsx`): actions, checks (optionally with a colour
//! swatch), headers, separators and one level of submenu, opened at the cursor and flipped into the
//! viewport by `gn_core::context_menu`. Mouse: hover highlights, click runs and closes, the scrim
//! closes. Keyboard (forwarded by the host): arrows/Home/End walk the selectable rows, Right/Enter
//! open a submenu, Left closes it, Enter runs the active row, Escape steps back out.


use gn_core::context_menu::{MenuEntry, MenuNavKey, flip_menu_position, menu_nav, selectable_indices};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::overlay::{Overlay, OverlayEvent};
use super::ui::scrim;
use crate::i18n::translate;
use crate::icon_data as ic;
use crate::logic::hex_u32;
use crate::theme::{Palette, pal, u};
use crate::views::widgets::icon;

const MENU_W: f32 = 220.0;
const SUB_W: f32 = 200.0;
const ROW_H: f32 = 30.0;
const SEP_H: f32 = 9.0;
const HEADER_H: f32 = 26.0;
const PAD: f32 = 12.0;

pub struct ContextMenu<A: Clone + 'static> {
    items: Vec<MenuEntry<A>>,
    origin: Point<Pixels>,
    active: Option<usize>,
    open_sub: Option<usize>,
    /// Keyboard focus is inside the open submenu.
    in_sub: bool,
    sub_active: Option<usize>,
    flip_sub: bool,
}

impl<A: Clone + 'static> EventEmitter<OverlayEvent<A>> for ContextMenu<A> {}

/// Rough rendered height of a list of entries (used for viewport flipping before layout exists).
fn estimated_height<A>(items: &[MenuEntry<A>]) -> f32 {
    PAD + items
        .iter()
        .map(|e| match e {
            MenuEntry::Separator => SEP_H,
            MenuEntry::Header { .. } => HEADER_H,
            _ => ROW_H,
        })
        .sum::<f32>()
}

impl<A: Clone + 'static> ContextMenu<A> {
    pub fn new(items: Vec<MenuEntry<A>>, origin: Point<Pixels>) -> Self {
        Self { items, origin, active: None, open_sub: None, in_sub: false, sub_active: None, flip_sub: false }
    }

    fn sub_items(&self) -> &[MenuEntry<A>] {
        match self.open_sub.and_then(|i| self.items.get(i)) {
            Some(MenuEntry::Submenu { items, .. }) => items,
            _ => &[],
        }
    }

    fn entry_action(entry: &MenuEntry<A>) -> Option<A> {
        match entry {
            MenuEntry::Action { action, disabled: false, .. } | MenuEntry::Check { action, disabled: false, .. } => Some(action.clone()),
            _ => None,
        }
    }

    fn open_submenu(&mut self, index: usize, keyboard: bool) {
        self.open_sub = Some(index);
        self.in_sub = keyboard;
        self.sub_active = if keyboard { selectable_indices(self.sub_items()).first().copied() } else { None };
    }

    fn pick(&mut self, action: A, cx: &mut Context<Self>) {
        cx.emit(OverlayEvent::Done(action));
    }

    fn nav_key(key: &str) -> Option<MenuNavKey> {
        Some(match key {
            "down" => MenuNavKey::ArrowDown,
            "up" => MenuNavKey::ArrowUp,
            "home" => MenuNavKey::Home,
            "end" => MenuNavKey::End,
            _ => return None,
        })
    }

    fn check_mark(&self, p: Palette) -> impl IntoElement {
        icon(ic::CHECK, 14.0).text_color(p.text1)
    }

    fn render_row(&self, index: usize, entry: &MenuEntry<A>, in_sub: bool, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let label = entry.label().map(|l| l.resolve(&translate)).unwrap_or_default();
        let (disabled, danger, checked, swatch, is_sub) = match entry {
            MenuEntry::Action { disabled, danger, .. } => (*disabled, *danger, false, None, false),
            MenuEntry::Check { disabled, checked, swatch, .. } => (*disabled, false, *checked, swatch.clone(), false),
            MenuEntry::Submenu { disabled, .. } => (*disabled, false, false, None, true),
            _ => return div().into_any_element(),
        };
        let active = if in_sub { self.sub_active == Some(index) } else { self.active == Some(index) };
        let action = Self::entry_action(entry);
        let id = SharedString::from(format!("ctx-{}-{index}", if in_sub { "s" } else { "m" }));
        let leading: AnyElement = match (&swatch, checked) {
            (Some(color), _) => div()
                .size(u(14.0))
                .rounded(u(2.0))
                .border_1()
                .border_color(p.hairline_strong)
                .bg(hex_u32(color).map_or(p.hairline_strong, |c| rgb(c).into()))
                .into_any_element(),
            (None, true) => self.check_mark(p).into_any_element(),
            _ => div().into_any_element(),
        };
        div()
            .id(id)
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(u(if in_sub { 8.0 } else { 12.0 }))
            .px(u(16.0))
            .py(u(6.0))
            .text_size(u(13.0))
            .text_color(if danger { p.danger } else { p.text1 })
            .when(disabled, |d| d.opacity(0.4))
            .when(!disabled, |d| d.cursor_pointer())
            .when(active && !disabled, |d| d.bg(p.surface_raised))
            .child(div().w(u(16.0)).flex_none().flex().justify_center().child(leading))
            .child(div().flex_1().whitespace_nowrap().child(label))
            .when(swatch.is_some() && checked, |d| d.child(self.check_mark(p)))
            .when(is_sub, |d| d.child(icon(ic::CHEVRON_RIGHT, 14.0).text_color(p.text2)))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if !*hovered || disabled {
                    return;
                }
                if in_sub {
                    this.sub_active = Some(index);
                    this.in_sub = true;
                } else {
                    this.active = Some(index);
                    this.in_sub = false;
                    if is_sub {
                        this.open_submenu(index, false);
                    } else {
                        this.open_sub = None;
                    }
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(action) = action.clone() {
                    this.pick(action, cx);
                }
            }))
            .into_any_element()
    }

    fn render_entries(&self, entries: &[MenuEntry<A>], in_sub: bool, p: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        entries
            .iter()
            .enumerate()
            .map(|(i, e)| match e {
                MenuEntry::Separator => div().my(u(4.0)).h(px(1.0)).w_full().bg(p.hairline).into_any_element(),
                MenuEntry::Header { .. } => div()
                    .px(u(16.0))
                    .pt(u(8.0))
                    .pb(u(2.0))
                    .text_size(u(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text2)
                    .child(e.label().map(|l| l.resolve(&translate).to_uppercase()).unwrap_or_default())
                    .into_any_element(),
                MenuEntry::Submenu { .. } if in_sub => div().into_any_element(),
                _ => {
                    let row = self.render_row(i, e, in_sub, p, cx);
                    match e {
                        MenuEntry::Submenu { items, disabled: false, .. } if self.open_sub == Some(i) => div()
                            .relative()
                            .child(row)
                            .child(self.render_submenu(items, p, cx))
                            .into_any_element(),
                        _ => row,
                    }
                }
            })
            .collect()
    }

    fn render_submenu(&self, items: &[MenuEntry<A>], p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.render_entries(items, true, p, cx);
        div()
            .absolute()
            .top(u(-6.0))
            .when(self.flip_sub, |d| d.right_full())
            .when(!self.flip_sub, |d| d.left_full())
            .min_w(u(SUB_W))
            .py(u(6.0))
            .rounded(u(12.0))
            .border_1()
            .border_color(p.hairline_strong)
            .bg(p.surface)
            .shadow_lg()
            .occlude()
            .children(rows)
    }
}

impl<A: Clone + 'static> Overlay for ContextMenu<A> {
    fn on_key(&mut self, ks: &Keystroke, _window: &mut Window, cx: &mut Context<Self>) -> bool {
        match ks.key.as_str() {
            "escape" => {
                if self.open_sub.is_some() {
                    self.open_sub = None;
                    self.in_sub = false;
                    self.sub_active = None;
                } else {
                    cx.emit(OverlayEvent::Dismiss);
                }
            }
            "enter" | "space" => {
                if self.in_sub {
                    if let Some(a) = self.sub_active.and_then(|i| self.sub_items().get(i)).and_then(Self::entry_action) {
                        self.pick(a, cx);
                    }
                } else if let Some(i) = self.active {
                    match self.items.get(i) {
                        Some(MenuEntry::Submenu { disabled: false, .. }) => self.open_submenu(i, true),
                        Some(entry) => {
                            if let Some(a) = Self::entry_action(entry) {
                                self.pick(a, cx);
                            }
                        }
                        None => {}
                    }
                }
            }
            "right" => {
                if let Some(i) = self.active
                    && !self.in_sub
                    && matches!(self.items.get(i), Some(MenuEntry::Submenu { disabled: false, .. }))
                {
                    self.open_submenu(i, true);
                }
            }
            "left" => {
                if self.in_sub {
                    self.open_sub = None;
                    self.in_sub = false;
                    self.sub_active = None;
                }
            }
            key => {
                if let Some(nav) = Self::nav_key(key) {
                    if self.in_sub {
                        self.sub_active = menu_nav(self.sub_items(), self.sub_active, nav);
                    } else {
                        self.active = menu_nav(&self.items, self.active, nav);
                        self.open_sub = None;
                    }
                }
            }
        }
        cx.notify();
        true
    }
}

impl<A: Clone + 'static> Render for ContextMenu<A> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let rem = window.rem_size() / px(16.0);
        let view = window.viewport_size();
        let pos = flip_menu_position(
            f32::from(self.origin.x),
            f32::from(self.origin.y),
            MENU_W * rem,
            estimated_height(&self.items) * rem,
            f32::from(view.width),
            f32::from(view.height),
        );
        self.flip_sub = pos.left + (MENU_W + SUB_W) * rem > f32::from(view.width);
        let rows = self.render_entries(&self.items.clone(), false, p, cx);
        scrim("ctx-scrim", false)
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Dismiss)))
            .on_mouse_down(MouseButton::Right, cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Dismiss)))
            .child(
                div()
                    .absolute()
                    .left(px(pos.left))
                    .top(px(pos.top))
                    .min_w(u(MENU_W))
                    .py(u(6.0))
                    .rounded(u(12.0))
                    .border_1()
                    .border_color(p.hairline_strong)
                    .bg(p.surface)
                    .shadow_lg()
                    .occlude()
                    .children(rows),
            )
    }
}
