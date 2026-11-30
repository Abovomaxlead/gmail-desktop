//! Two tiny modals standing in for the browser's `confirm()` / `prompt()` the TS app used: a message
//! with Cancel/OK, and a single-line text prompt (label rename, new sublabel).

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use super::overlay::{Overlay, OverlayEvent};
use super::ui::{centered, modal_card, primary_button, scrim, text_button, text_field};
use crate::i18n::t;
use crate::theme::{pal, u};

pub struct ConfirmDialog {
    message: String,
    danger: bool,
}

impl ConfirmDialog {
    pub fn new(message: String, danger: bool) -> Self {
        Self { message, danger }
    }
}

impl EventEmitter<OverlayEvent<()>> for ConfirmDialog {}

impl Overlay for ConfirmDialog {
    fn on_key(&mut self, ks: &Keystroke, _: &mut Window, cx: &mut Context<Self>) -> bool {
        match ks.key.as_str() {
            "enter" => cx.emit(OverlayEvent::Done(())),
            "escape" => cx.emit(OverlayEvent::Dismiss),
            _ => {}
        }
        true
    }
}

impl Render for ConfirmDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let ok = primary_button("confirm-ok", t("dialog.ok"), true, p);
        let ok = if self.danger { ok.bg(p.danger) } else { ok };
        scrim("confirm-scrim", true)
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Dismiss)))
            .child(centered(
                modal_card(p, 420.0)
                    .p(u(24.0))
                    .gap(u(20.0))
                    .child(div().text_size(u(14.0)).line_height(relative(1.45)).child(self.message.clone()))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(u(8.0))
                            .child(
                                text_button("confirm-cancel", t("common.cancel"), p.text2, p)
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Dismiss))),
                            )
                            .child(ok.on_click(cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Done(()))))),
                    ),
            ))
    }
}

pub struct PromptDialog {
    title: String,
    input: Entity<InputState>,
    _sub: Subscription,
}

impl PromptDialog {
    pub fn new(title: String, initial: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |s, cx| s.set_value(initial, window, cx));
        let handle = input.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        let sub = cx.subscribe(&input, |this: &mut Self, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.submit(cx);
            }
        });
        Self { title, input, _sub: sub }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let v = self.input.read(cx).value().trim().to_string();
        if !v.is_empty() {
            cx.emit(OverlayEvent::Done(v));
        }
    }
}

impl EventEmitter<OverlayEvent<String>> for PromptDialog {}

impl Overlay for PromptDialog {
    fn on_key(&mut self, ks: &Keystroke, _: &mut Window, cx: &mut Context<Self>) -> bool {
        if ks.key == "escape" {
            cx.emit(OverlayEvent::Dismiss);
            return true;
        }
        false
    }
}

impl Render for PromptDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let empty = self.input.read(cx).value().trim().is_empty();
        scrim("prompt-scrim", true)
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Dismiss)))
            .child(centered(
                modal_card(p, 380.0)
                    .p(u(24.0))
                    .gap(u(14.0))
                    .child(div().text_size(u(14.0)).font_weight(FontWeight::SEMIBOLD).child(self.title.clone()))
                    .child(text_field(&self.input))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(u(8.0))
                            .child(
                                text_button("prompt-cancel", t("common.cancel"), p.text2, p)
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Dismiss))),
                            )
                            .child(
                                primary_button("prompt-ok", t("dialog.ok"), !empty, p)
                                    .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                            ),
                    ),
            ))
    }
}
