//! The "Move to" quick-filter picker (`MoveToMenu.tsx`, `v` / Ctrl+Shift+V): filters the targets of
//! `gn_core::move_to` as you type, arrow keys move a clamped highlight, Enter or a click picks.

use gn_core::move_to::{MoveTarget, filter_targets, move_to_targets, step_active_index};
use gn_core::{LabelRow, ThreadRow};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::overlay::{Overlay, OverlayEvent};
use super::ui::{centered, modal_card, scrim, text_field};
use crate::i18n::{t, translate};
use crate::theme::{pal, u};

pub struct MoveToMenu {
    all: Vec<MoveTarget>,
    input: Entity<InputState>,
    active: usize,
    scroll: ScrollHandle,
    _sub: Subscription,
}

impl MoveToMenu {
    pub fn new(thread: &ThreadRow, labels: &[LabelRow], window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("moveTo.filterPlaceholder")));
        let handle = input.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        let sub = cx.subscribe(&input, |this: &mut Self, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                this.active = 0;
                cx.notify();
            }
        });
        Self { all: move_to_targets(thread, labels), input, active: 0, scroll: ScrollHandle::new(), _sub: sub }
    }

    fn shown(&self, cx: &App) -> Vec<MoveTarget> {
        filter_targets(&self.all, &self.input.read(cx).value(), &translate)
    }

    fn pick(&mut self, target: MoveTarget, cx: &mut Context<Self>) {
        cx.emit(OverlayEvent::Done(target));
    }
}

impl EventEmitter<OverlayEvent<MoveTarget>> for MoveToMenu {}

impl Overlay for MoveToMenu {
    fn on_key(&mut self, ks: &Keystroke, _: &mut Window, cx: &mut Context<Self>) -> bool {
        let shown = self.shown(cx);
        let active = self.active.min(shown.len().saturating_sub(1));
        match ks.key.as_str() {
            "escape" => cx.emit(OverlayEvent::Dismiss),
            "down" => {
                self.active = step_active_index(shown.len(), active, 1);
                self.scroll.scroll_to_item(self.active);
            }
            "up" => {
                self.active = step_active_index(shown.len(), active, -1);
                self.scroll.scroll_to_item(self.active);
            }
            "enter" => {
                if let Some(target) = shown.get(active) {
                    self.pick(target.clone(), cx);
                }
            }
            _ => return false,
        }
        cx.notify();
        true
    }
}

impl Render for MoveToMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let shown = self.shown(cx);
        // Re-clamp after the filter shrinks under the cursor.
        let active = self.active.min(shown.len().saturating_sub(1));
        let rows = shown.iter().enumerate().map(|(i, target)| {
            let tg = target.clone();
            div()
                .id(SharedString::from(format!("move-{}", target.id)))
                .w_full()
                .flex()
                .items_center()
                .px(u(8.0))
                .py(u(6.0))
                .rounded(u(6.0))
                .text_size(u(13.0))
                .cursor_pointer()
                .hover(move |s| s.bg(p.hover))
                .when(i == active, |d| d.bg(p.hover))
                .child(target.name.resolve(&translate))
                .on_click(cx.listener(move |this, _, _, cx| this.pick(tg.clone(), cx)))
        });
        scrim("move-scrim", true)
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Dismiss)))
            .child(centered(
                modal_card(p, 360.0)
                    .p(u(16.0))
                    .gap(u(8.0))
                    .child(div().text_size(u(14.0)).font_weight(FontWeight::SEMIBOLD).child(t("moveTo.title")))
                    .child(text_field(&self.input))
                    .child(
                        div()
                            .id("move-list")
                            .max_h(u(320.0))
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .when(shown.is_empty(), |d| {
                                d.child(div().px(u(8.0)).py(u(6.0)).text_size(u(13.0)).text_color(p.text2).child(t("moveTo.empty")))
                            })
                            .children(rows),
                    ),
            ))
    }
}
