//! The top header bar (Gmail wordmark, search slot, settings gear, account switcher menu) and the
//! permanent reconnect strip. Ports `AccountSwitcher.tsx` and `ReconnectBar.tsx`.

use std::collections::HashMap;

use gn_core::unread_badge::{aggregate_unread_badge, badge_text};
use gn_core::{AccountRow, ConnectionState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::widgets::{avatar, icon, icon_button, menu_surface, spinner, tooltip};
use crate::app::{MailApp, MailAppEvent};
use crate::i18n::{t, t_args};
use crate::icon_data as ic;
use crate::logic::{hex_u32, initial_of};
use crate::theme::{Palette, u};

const AMBER: u32 = 0xb06000;
const GREEN: u32 = 0x1e8e3e;

fn account_color(a: &AccountRow, p: Palette) -> Hsla {
    a.color.as_deref().and_then(hex_u32).map_or(p.accent, |c| rgb(c).into())
}

impl MailApp {
    /// Amber strip while Google has disconnected one or more accounts; reconnects directly for one.
    pub(crate) fn render_reconnect_bar(&mut self, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let broken: Vec<&AccountRow> = self.accounts.iter().filter(|a| a.connection_state == ConnectionState::ReconnectNeeded).collect();
        let first = broken.first()?;
        let single = broken.len() == 1;
        let message = if single {
            t_args("reconnect.bar.one", &[("email", &first.email)])
        } else {
            t_args("reconnect.bar.many", &[("count", &broken.len().to_string())])
        };
        let first_id = first.id;
        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(u(12.0))
                .px(u(16.0))
                .py(u(8.0))
                .text_size(u(13.0))
                .text_color(p.text1)
                .bg(rgba(0xb0600020))
                .border_b_1()
                .border_color(rgb(AMBER))
                .child(icon(ic::WARNING, 16.0).text_color(rgb(AMBER)))
                .child(div().flex_1().child(message))
                .child(
                    div()
                        .id("reconnect-bar-btn")
                        .flex_none()
                        .px(u(8.0))
                        .py(u(4.0))
                        .rounded(u(4.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(AMBER))
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.hover))
                        .child(t(if single { "common.reconnect" } else { "reconnect.bar.review" }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if single {
                                this.reconnect_account(first_id, cx)
                            } else {
                                cx.emit(MailAppEvent::ReviewReconnect)
                            }
                        })),
                )
                .into_any_element(),
        )
    }

    pub(crate) fn render_header(&mut self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.active.and_then(|id| self.accounts.iter().find(|a| a.id == id));
        let unread: HashMap<i64, u32> = self.unread.iter().map(|(k, v)| (*k, *v)).collect();
        let badge_total = aggregate_unread_badge(&self.accounts, &unread);
        let avatar_color: Hsla = selected.map_or(p.accent, |a| account_color(a, p));
        let initial = selected.map(|a| initial_of(&a.email)).unwrap_or_default();

        let logo = div()
            .w(u(216.0))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(u(8.0))
            .child(
                div()
                    .relative()
                    .w(u(30.0))
                    .h(u(24.0))
                    .flex_none()
                    .child(icon(ic::LOGO_FRAME, 30.0).absolute().top(u(-3.0)).left_0().text_color(rgb(0xc5221f)))
                    .child(icon(ic::LOGO, 30.0).absolute().top(u(-3.0)).left_0().text_color(rgb(0xea4335))),
            )
            .child(div().text_size(u(21.0)).text_color(p.text2).child("Gmail"));

        let search: AnyElement = match &self.search_slot {
            Some(view) => div().w_full().max_w(u(720.0)).child(view.clone()).into_any_element(),
            None => div()
                .w_full()
                .max_w(u(720.0))
                .h(u(48.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(u(12.0))
                .px(u(16.0))
                .rounded_full()
                .bg(p.surface_raised)
                .text_size(u(16.0))
                .text_color(p.text2)
                .child(icon(ic::SEARCH, 20.0).text_color(p.text2))
                .child(t("search.placeholder"))
                .into_any_element(),
        };

        let avatar_btn = div()
            .relative()
            .ml(u(6.0))
            .child(
                div()
                    .id("account-avatar")
                    .cursor_pointer()
                    .child(avatar(32.0, 0, initial).bg(avatar_color))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.account_menu_open = !this.account_menu_open;
                        cx.notify();
                    })),
            )
            .when(badge_total > 0, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(u(-4.0))
                        .right(u(-4.0))
                        .h(u(16.0))
                        .min_w(u(16.0))
                        .px(u(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(rgb(0xd93025))
                        .text_size(u(10.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(0xffffff))
                        .child(badge_text(badge_total)),
                )
            })
            .when(self.account_menu_open, |d| d.child(deferred(self.render_account_menu(p, cx)).with_priority(5)));

        div()
            .h(u(64.0))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(u(16.0))
            .px(u(16.0))
            .rounded(u(16.0))
            .bg(p.surface)
            .child(logo)
            .child(div().flex_1().flex().justify_center().child(search))
            .child(
                div()
                    .ml_auto()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(4.0))
                    .child(
                        icon_button("open-settings", ic::SETTINGS, 44.0, 22.0, p.text2, p)
                            .tooltip(tooltip(t("account.settings")))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(MailAppEvent::OpenSettings))),
                    )
                    .child(avatar_btn),
            )
            .into_any_element()
    }

    fn render_account_menu(&mut self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let selected_id = self.active;
        let rows = self.accounts.iter().map(|a| {
            let id = a.id;
            let is_selected = selected_id == Some(id);
            let needs_reconnect = a.connection_state == ConnectionState::ReconnectNeeded;
            let unread = self.unread.get(&id).copied().unwrap_or(0);
            div()
                .id(SharedString::from(format!("acct-{id}")))
                .flex()
                .flex_row()
                .items_center()
                .gap(u(12.0))
                .px(u(16.0))
                .py(u(10.0))
                .border_b_1()
                .border_color(p.hairline)
                .cursor_pointer()
                .when(is_selected, |d| d.bg(p.row_selected))
                .hover(move |s| s.bg(p.surface_raised))
                .child(avatar(28.0, 0, initial_of(&a.email)).bg(account_color(a, p)))
                .child(
                    div()
                        .id(SharedString::from(format!("acct-dot-{id}")))
                        .size(u(6.0))
                        .flex_none()
                        .rounded_full()
                        .bg(rgb(if needs_reconnect { AMBER } else { GREEN }))
                        .tooltip(tooltip(t(if needs_reconnect { "account.needsReconnect" } else { "account.connected" }))),
                )
                .child(div().min_w_0().flex_1().truncate().text_size(u(14.0)).child(a.email.clone()))
                .when(unread > 0, |d| d.child(div().flex_none().text_size(u(12.0)).text_color(p.text2).child(unread.to_string())))
                .when(needs_reconnect, |d| {
                    d.child(
                        div()
                            .id(SharedString::from(format!("acct-reconnect-{id}")))
                            .flex_none()
                            .px(u(8.0))
                            .py(u(4.0))
                            .rounded_full()
                            .text_size(u(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(AMBER))
                            .hover(move |s| s.bg(p.hover))
                            .child(t("common.reconnect"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.reconnect_account(id, cx);
                            })),
                    )
                })
                .when(is_selected, |d| {
                    let muted = a.notifications_muted;
                    d.child(
                        icon_button(
                            SharedString::from(format!("acct-mute-{id}")),
                            if muted { ic::BELL_OFF } else { ic::BELL },
                            28.0,
                            16.0,
                            p.text2,
                            p,
                        )
                        .tooltip(tooltip(t("account.notifications")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_account_mute(id, cx);
                        })),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.account_menu_open = false;
                    if this.active != Some(id) {
                        this.select_account(id, cx);
                    }
                    cx.notify();
                }))
        });
        let busy = self.add_account_busy;
        menu_surface(p)
            .absolute()
            .top(u(40.0))
            .right_0()
            .w(u(320.0))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.account_menu_open {
                    this.account_menu_open = false;
                    cx.notify();
                }
            }))
            .children(rows)
            .child(
                div()
                    .id("acct-add")
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(8.0))
                    .px(u(16.0))
                    .py(u(10.0))
                    .text_size(u(14.0))
                    .when(busy, |d| d.opacity(0.6))
                    .when(!busy, |d| d.cursor_pointer().hover(move |s| s.bg(p.surface_raised)))
                    .map(|d| {
                        if busy {
                            d.child(spinner("add-account-spin", 16.0, p.text2)).child(t("account.waitingConsent"))
                        } else {
                            d.child(icon(ic::PLUS, 16.0).text_color(p.text2)).child(t("account.add"))
                        }
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.add_account(cx))),
            )
    }
}
