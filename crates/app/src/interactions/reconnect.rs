//! The blocking reconnect modal for several broken accounts (`ReconnectDialog.tsx`): one row per
//! disconnected account with its own Reconnect button, an inline failure message per row (wrong
//! Google account, aborted consent) that leaves the dialog open, and "Later" to dismiss while the
//! permanent bar stays behind.

use std::collections::HashMap;

use gn_core::reconnect_state::{disconnected_accounts, reconnect_error_message};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::overlay::{Overlay, OverlayEvent};
use super::ui::{centered, modal_card, scrim, text_button};
use crate::app::MailApp;
use crate::i18n::{t, translate};
use crate::icon_data as ic;
use crate::theme::{pal, u};
use crate::views::widgets::icon;

const AMBER: u32 = 0xb06000;

pub struct ReconnectDialog {
    app: WeakEntity<MailApp>,
    busy: Option<i64>,
    errors: HashMap<i64, String>,
}

impl ReconnectDialog {
    pub fn new(app: WeakEntity<MailApp>) -> Self {
        Self { app, busy: None, errors: HashMap::new() }
    }

    fn attempt(&mut self, account: i64, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        let Ok(backend) = self.app.read_with(cx, |a, _| a.backend().clone()) else { return };
        self.busy = Some(account);
        self.errors.remove(&account);
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { backend.reconnect_account(account) }).await;
            this.update(cx, |this, cx| {
                this.busy = None;
                let message = match result {
                    Ok(r) => reconnect_error_message(&r, &translate),
                    Err(e) => Some(crate::i18n::t_args("reconnect.failed", &[("error", &format!("{e:#}"))])),
                };
                if let Some(m) = message {
                    this.errors.insert(account, m);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}

impl EventEmitter<OverlayEvent<()>> for ReconnectDialog {}

impl Overlay for ReconnectDialog {
    fn on_key(&mut self, ks: &Keystroke, _: &mut Window, cx: &mut Context<Self>) -> bool {
        if ks.key == "escape" {
            cx.emit(OverlayEvent::Done(()));
        }
        true
    }
}

impl Render for ReconnectDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let broken: Vec<(i64, String)> = self
            .app
            .read_with(cx, |a, _| disconnected_accounts(a.accounts()).into_iter().map(|a| (a.id, a.email.clone())).collect())
            .unwrap_or_default();
        let rows = broken.into_iter().map(|(id, email)| {
            let busy = self.busy == Some(id);
            let error = self.errors.get(&id).cloned();
            let label = if busy {
                t("reconnect.working")
            } else if error.is_some() {
                t("reconnect.retry")
            } else {
                t("common.reconnect")
            };
            let idle = self.busy.is_none();
            div()
                .py(u(10.0))
                .border_t_1()
                .border_color(p.hairline)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(u(12.0))
                        .child(div().min_w_0().flex_1().truncate().text_size(u(13.0)).child(email))
                        .child(
                            div()
                                .id(SharedString::from(format!("reconnect-{id}")))
                                .flex_none()
                                .px(u(12.0))
                                .py(u(6.0))
                                .rounded_full()
                                .text_size(u(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .bg(rgb(AMBER))
                                .text_color(rgb(0xffffff))
                                .when(idle, |d| d.cursor_pointer())
                                .when(!idle, |d| d.opacity(0.6))
                                .child(label)
                                .on_click(cx.listener(move |this, _, _, cx| this.attempt(id, cx))),
                        ),
                )
                .when_some(error, |d, e| d.child(div().mt(u(6.0)).text_size(u(12.0)).text_color(rgb(AMBER)).child(e)))
        });
        scrim("reconnect-scrim", true)
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Done(()))))
            .child(centered(
                modal_card(p, 520.0)
                    .p(u(24.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(u(8.0))
                            .mb(u(12.0))
                            .text_color(rgb(AMBER))
                            .child(icon(ic::WARNING, 18.0).text_color(rgb(AMBER)))
                            .child(div().text_size(u(16.0)).font_weight(FontWeight::SEMIBOLD).child(t("reconnect.dialogTitle"))),
                    )
                    .child(div().mb(u(16.0)).text_size(u(13.0)).text_color(p.text2).child(t("reconnect.dialogBody")))
                    .child(div().id("reconnect-rows").min_h_0().overflow_y_scroll().children(rows))
                    .child(
                        div()
                            .mt(u(16.0))
                            .pt(u(12.0))
                            .border_t_1()
                            .border_color(p.hairline)
                            .flex()
                            .flex_row()
                            .justify_end()
                            .child(
                                text_button("reconnect-later", t("reconnect.later"), p.text2, p)
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Done(())))),
                            ),
                    ),
            ))
    }
}
