//! Small strips shared by the server-backed tabs: `ActiveAccountHeader`, `ReconnectBanner`, the load
//! error strip with Retry, and the "add an account" placeholder (`TabPlaceholder`).

use gpui_kit::*;

use super::primitives::{Handler, outline_pill};
use crate::i18n::{t, t_args};
use crate::theme::{Palette, u};

/// One line saying whose server-side settings are being edited.
pub fn active_account_header(email: &str, p: Palette) -> Div {
    div().mb(u(4.0)).text_size(u(13.0)).text_color(p.text2).child(t_args("common.settingsFor", &[("email", email)]))
}

/// Slim strip shown when the account lacks the settings scope, with a Reconnect action.
pub fn reconnect_banner<V: 'static>(email: &str, on_reconnect: Handler<V>, p: Palette, cx: &mut Context<V>) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(u(16.0))
        .px(u(14.0))
        .py(u(10.0))
        .mb(u(16.0))
        .rounded(u(8.0))
        .bg(p.surface_raised)
        .child(div().text_size(u(13.0)).text_color(p.text2).child(t_args("reconnect.message", &[("email", email)])))
        .child(
            div()
                .id("reconnect-banner-action")
                .flex_none()
                .cursor_pointer()
                .text_size(u(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.accent)
                .child(t("common.reconnect"))
                .on_click(cx.listener(move |this, _, window, cx| on_reconnect(this, window, cx))),
        )
}

/// Inline error with a Retry pill.
pub fn load_error_strip<V: 'static>(id: &'static str, message: String, on_retry: Handler<V>, p: Palette, cx: &mut Context<V>) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(u(12.0))
        .px(u(14.0))
        .py(u(10.0))
        .rounded(u(10.0))
        .border_1()
        .border_color(p.hairline_strong)
        .text_size(u(13.0))
        .text_color(p.danger)
        .child(message)
        .child(outline_pill(id, t("common.retry"), false, p).text_color(p.text1).on_click(cx.listener(move |this, _, window, cx| on_retry(this, window, cx))))
}

/// Neutral empty state used when there is no account to edit.
pub fn tab_placeholder(text: String, p: Palette) -> Div {
    div().py(u(18.0)).text_size(u(13.0)).text_color(p.text2).child(text)
}
