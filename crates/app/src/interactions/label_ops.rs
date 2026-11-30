//! Label mutations shared by the label manager, the sidebar label menu and sublabel creation. Each
//! runs one backend call for the active account in the background; Gmail confirms through the store
//! events the shell already reloads on, and a failure shows the generic action-failed toast.

use gn_core::label_colors::GMAIL_LABEL_COLORS;
use gn_core::{LabelListVisibility, LabelRow, MailBackend, MessageListVisibility};
use gpui_kit::*;

use crate::app::MailApp;
use crate::i18n::t_args;

pub(super) fn call(
    app: &WeakEntity<MailApp>,
    cx: &mut App,
    f: impl FnOnce(&dyn MailBackend, i64) -> anyhow::Result<()> + Send + 'static,
) {
    app.update(cx, |app, cx| {
        let Some(account) = app.active_account() else { return };
        app.run_bg(
            cx,
            move |b| f(b.as_ref(), account),
            |app, result, cx| {
                if let Err(e) = result {
                    app.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx);
                }
            },
        );
    })
    .ok();
}

pub(super) fn create(app: &WeakEntity<MailApp>, cx: &mut App, name: String, color: Option<(String, String)>) {
    call(app, cx, move |b, account| {
        b.create_label(account, &name, color.as_ref().map(|c| c.0.as_str()), color.as_ref().map(|c| c.1.as_str()))
    });
}

/// Renaming keeps the label's palette colour (a colour outside the palette is dropped, as in the TS app).
pub(super) fn rename(app: &WeakEntity<MailApp>, cx: &mut App, label: &LabelRow, name: &str) {
    let (id, name) = (label.id.clone(), name.to_string());
    let palette = label.color.as_deref().and_then(|c| GMAIL_LABEL_COLORS.iter().find(|g| g.bg == c));
    let (bg, text) = (palette.map(|c| c.bg.to_string()), palette.map(|c| c.text.to_string()));
    call(app, cx, move |b, account| b.update_label(account, &id, &name, bg.as_deref(), text.as_deref()));
}

pub(super) fn set_color(app: &WeakEntity<MailApp>, cx: &mut App, label: &LabelRow, color: Option<(String, String)>) {
    let (id, name) = (label.id.clone(), label.name.clone());
    call(app, cx, move |b, account| {
        b.update_label(account, &id, &name, color.as_ref().map(|c| c.0.as_str()), color.as_ref().map(|c| c.1.as_str()))
    });
}

pub(super) fn set_visibility(app: &WeakEntity<MailApp>, cx: &mut App, label: &LabelRow, list: LabelListVisibility, message: MessageListVisibility) {
    let id = label.id.clone();
    call(app, cx, move |b, account| b.update_label_visibility(account, &id, list, message));
}

pub(super) fn delete(app: &WeakEntity<MailApp>, cx: &mut App, label_id: String) {
    call(app, cx, move |b, account| b.delete_label(account, &label_id));
}
