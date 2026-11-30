//! The 68px full-height app rail: hamburger (collapses the mail sidebar, only while the mail pane is
//! active) plus the Mail/Calendar/Chat/Meet pane switcher. Port of `Rail.tsx`.

use gn_core::{Pane, RAIL_WIDTH};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::widgets::{icon, tooltip};
use crate::app::MailApp;
use crate::i18n::t;
use crate::icon_data as ic;
use crate::theme::{Palette, u};

const PANES: [(Pane, &str, &str); 4] = [
    (Pane::Mail, "rail.mail", ic::PANE_MAIL),
    (Pane::Calendar, "rail.calendar", ic::PANE_CALENDAR),
    (Pane::Chat, "rail.chat", ic::PANE_CHAT),
    (Pane::Meet, "rail.meet", ic::PANE_MEET),
];

impl MailApp {
    pub(crate) fn render_rail(&mut self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let mail_active = self.pane == Pane::Mail;
        let collapsed = self.settings.sidebar_collapsed;
        let hamburger = div()
            .id("rail-hamburger")
            .mb(u(8.0))
            .size(u(48.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_color(p.text2)
            .child(icon(ic::MENU, 22.0).text_color(p.text2))
            .map(|d| {
                if mail_active {
                    d.cursor_pointer()
                        .hover(move |s| s.bg(p.hover))
                        .tooltip(tooltip(t(if collapsed { "rail.expandSidebar" } else { "rail.collapseSidebar" })))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)))
                } else {
                    d.opacity(0.5)
                }
            });
        div()
            .w(u(RAIL_WIDTH))
            .flex_none()
            .h_full()
            .pt(u(8.0))
            .flex()
            .flex_col()
            .items_center()
            .bg(p.bg)
            .child(hamburger)
            .children(PANES.iter().map(|&(pane, key, glyph)| {
                let active = pane == self.pane;
                div()
                    .id(SharedString::from(format!("rail-{key}")))
                    .mt(u(4.0))
                    .w(u(56.0))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(u(2.0))
                    .py(u(4.0))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.set_pane(pane, cx)))
                    .child(
                        div()
                            .w(u(56.0))
                            .h(u(32.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .text_color(if active { p.text1 } else { p.text2 })
                            .when(active, |d| d.bg(p.accent_soft))
                            .hover(move |s| s.bg(if active { p.accent_soft } else { p.hover }))
                            .child(icon(glyph, 24.0).text_color(if active { p.text1 } else { p.text2 })),
                    )
                    .child(
                        div()
                            .text_size(u(11.0))
                            .text_color(if active { p.text1 } else { p.text2 })
                            .when(active, |d| d.font_weight(FontWeight::MEDIUM))
                            .child(t(key)),
                    )
            }))
            .into_any_element()
    }
}

