//! The root layout: rail | (reconnect bar, header, activity bar, sidebar + main card). The main card holds
//! the list/reader according to the reading-pane layout (right/bottom/off), the drafts/snoozed panels,
//! the settings slot, or the empty state when there are no accounts. Non-mail panes show their slot.

use gn_core::settings::{PaneLayout, list_column_range};
use gn_core::view::View;
use gn_core::Pane;
use gpui_kit::*;

use super::widgets::{activity_bar, icon};
use crate::app::MailApp;
use crate::i18n::t;
use crate::icon_data as ic;
use crate::theme::{Palette, pal, u};

impl Render for MailApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_window_scale(window);
        let p = pal(cx);
        let rail = self.render_rail(p, cx);
        let toast = self.render_toast(p, cx);
        let main: AnyElement = if self.pane == Pane::Mail { self.render_mail_shell(p, cx) } else { self.render_pane(p) };
        div()
            .relative()
            .size_full()
            .flex()
            .flex_row()
            .bg(p.bg)
            .text_color(p.text1)
            .text_size(u(14.0))
            .child(rail)
            .child(main)
            .children(toast)
            .children(self.overlays.iter().cloned())
    }
}

impl MailApp {
    fn render_pane(&mut self, p: Palette) -> AnyElement {
        let content: AnyElement = match self.pane_slots.get(&self.pane) {
            Some(view) => div().size_full().child(view.clone()).into_any_element(),
            None => {
                let key = match self.pane {
                    Pane::Calendar => "rail.calendar",
                    Pane::Chat => "rail.chat",
                    Pane::Meet => "rail.meet",
                    Pane::Mail => "rail.mail",
                };
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(u(15.0))
                    .text_color(p.text2)
                    .child(crate::i18n::t_args("pane.placeholder", &[("name", &t(key))]))
                    .into_any_element()
            }
        };
        div()
            .flex_1()
            .min_w_0()
            .mt(u(12.0))
            .mr(u(8.0))
            .mb(u(8.0))
            .rounded(u(16.0))
            .overflow_hidden()
            .bg(p.surface)
            .child(content)
            .into_any_element()
    }

    fn render_mail_shell(&mut self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let collapsed = self.settings.sidebar_collapsed;
        let activity = self.busy.any();
        let reconnect = self.render_reconnect_bar(p, cx);
        let header = self.render_header(p, cx);
        let sidebar = self.render_sidebar(p, cx);
        let card = self.render_main_card(p, cx);
        let sidebar_w = self.sidebar_width();
        div()
            .flex_1()
            .min_w_0()
            .mt(u(12.0))
            .flex()
            .flex_col()
            .bg(p.bg)
            .children(reconnect)
            .child(header)
            .child(activity_bar(activity, p))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .px(u(8.0))
                    .pb(u(8.0))
                    .gap(u(if collapsed { 0.0 } else { 8.0 }))
                    .child(div().w(u(sidebar_w)).flex_none().h_full().overflow_hidden().child(div().w(u(sidebar_w.max(1.0))).h_full().child(sidebar)))
                    .child(card),
            )
            .into_any_element()
    }

    fn render_main_card(&mut self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let card = div().flex().flex_1().min_w_0().h_full().overflow_hidden().rounded(u(16.0)).bg(p.surface).shadow_sm();
        if self.accounts_loaded && self.accounts.is_empty() && self.view != View::Settings {
            return card
                .flex_col()
                .items_center()
                .justify_center()
                .gap(u(12.0))
                .child(icon(ic::EMPTY_MAIL, 64.0).text_color(p.text3))
                .child(div().text_size(u(20.0)).child(t("shell.noAccounts")))
                .child(div().text_size(u(14.0)).text_color(p.text2).child(t("shell.noAccountsHint")))
                .child(
                    div()
                        .id("empty-add-account")
                        .mt(u(8.0))
                        .px(u(24.0))
                        .py(u(10.0))
                        .rounded_full()
                        .bg(p.accent)
                        .text_color(p.on_accent)
                        .cursor_pointer()
                        .child(t("account.add"))
                        .on_click(cx.listener(|this, _, _, cx| this.add_account(cx))),
                )
                .into_any_element();
        }
        let reader = self.reader.clone();
        match self.view.clone() {
            View::Settings => card
                .child(match self.settings_slot.clone() {
                    Some(v) => div().size_full().child(v).into_any_element(),
                    None => div().size_full().flex().items_center().justify_center().text_color(p.text2).child(t("shell.settingsUnavailable")).into_any_element(),
                })
                .into_any_element(),
            View::Drafts => card.flex_row().child(self.render_drafts_panel(p, cx)).child(reader).into_any_element(),
            View::Snoozed => card.flex_row().child(self.render_snoozed_panel(p, cx)).child(reader).into_any_element(),
            _ => {
                let list = self.render_list_column(p, cx);
                match self.settings.pane_layout {
                    PaneLayout::Right => {
                        let (min, max) = list_column_range(self.settings.list_width);
                        card.flex_row().child(div().w(u(max)).min_w(u(min)).flex_none().h_full().child(list)).child(reader).into_any_element()
                    }
                    PaneLayout::Bottom => card
                        .flex_col()
                        .child(div().h(relative(0.42)).min_h(u(140.0)).flex_none().w_full().border_b_1().border_color(p.hairline).child(list))
                        .child(reader)
                        .into_any_element(),
                    PaneLayout::Off => {
                        if self.open_thread_id.is_some() {
                            card.flex_col()
                                .child(
                                    div().flex_none().border_b_1().border_color(p.hairline).px(u(12.0)).py(u(6.0)).child(
                                        div()
                                            .id("reader-back")
                                            .w_auto()
                                            .self_start()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(u(6.0))
                                            .px(u(12.0))
                                            .py(u(4.0))
                                            .rounded_full()
                                            .text_size(u(14.0))
                                            .text_color(p.accent)
                                            .cursor_pointer()
                                            .hover(move |s| s.bg(p.hover))
                                            .child(icon(ic::ARROW_LEFT, 16.0).text_color(p.accent))
                                            .child(t("reader.back"))
                                            .on_click(cx.listener(|this, _, _, cx| this.close_thread(cx))),
                                    ),
                                )
                                .child(reader)
                                .into_any_element()
                        } else {
                            card.flex_col().child(list).into_any_element()
                        }
                    }
                }
            }
        }
    }
}
