//! Plumbing shared by the Settings panels: running blocking backend calls off the UI thread, reading
//! the settings account (the active one, else the first), and applying a `Settings` change through
//! `MailApp::update_settings`.

use std::sync::Arc;

use gn_core::settings::Settings;
use gn_core::{AccountRow, MailBackend};
use gpui_kit::*;

use crate::app::MailApp;

/// Runs `work` on a background thread, then `done` on the view.
pub fn run_bg<V: 'static, R: Send + 'static>(
    cx: &mut Context<V>,
    backend: Arc<dyn MailBackend>,
    work: impl FnOnce(Arc<dyn MailBackend>) -> R + Send + 'static,
    done: impl FnOnce(&mut V, R, &mut Context<V>) + 'static,
) {
    cx.spawn(async move |this, cx| {
        let result = cx.background_spawn(async move { work(backend) }).await;
        this.update(cx, |this, cx| done(this, result, cx)).ok();
    })
    .detach();
}

/// [`run_bg`] whose completion also gets the window (needed to fill text inputs).
pub fn run_bg_in<V: 'static, R: Send + 'static>(
    window: &mut Window,
    cx: &mut Context<V>,
    backend: Arc<dyn MailBackend>,
    work: impl FnOnce(Arc<dyn MailBackend>) -> R + Send + 'static,
    done: impl FnOnce(&mut V, R, &mut Window, &mut Context<V>) + 'static,
) {
    cx.spawn_in(window, async move |this, cx| {
        let result = cx.background_spawn(async move { work(backend) }).await;
        this.update_in(cx, |this, window, cx| done(this, result, window, cx)).ok();
    })
    .detach();
}

/// The account whose server-side settings the tabs edit: the active one, else the first.
pub fn settings_account(app: &Entity<MailApp>, cx: &App) -> Option<AccountRow> {
    let app = app.read(cx);
    let accounts = app.accounts();
    app.active_account().and_then(|id| accounts.iter().find(|a| a.id == id)).or_else(|| accounts.first()).cloned()
}

pub fn current_settings(app: &Entity<MailApp>, cx: &App) -> Settings {
    app.read(cx).settings().clone()
}

/// Applies `change` to the global settings (live: theme, density, language, scale...) and persists it.
pub fn change_settings<V: 'static>(app: &Entity<MailApp>, cx: &mut Context<V>, change: impl FnOnce(&mut Settings)) {
    app.update(cx, |app, cx| app.update_settings(change, cx));
}

/// A [`Handler`](super::primitives::Handler) applying `change` to the global settings.
pub fn setting<V: 'static>(app: &Entity<MailApp>, change: impl Fn(&mut Settings) + 'static) -> super::primitives::Handler<V> {
    let app = app.clone();
    std::rc::Rc::new(move |_this, _window, cx| change_settings(&app, cx, &change))
}

/// Optimistically edits the shell's account list (colour, order, mute, badge, sound).
pub fn patch_accounts<V: 'static>(app: &Entity<MailApp>, cx: &mut Context<V>, f: impl FnOnce(&mut Vec<AccountRow>)) {
    app.update(cx, |app, cx| {
        f(&mut app.accounts);
        cx.notify();
    });
}

/// Runs an account mutation on the backend. A failure toasts the error and re-reads the account list
/// so an optimistic edit does not linger.
pub fn account_action<V: 'static>(
    app: &Entity<MailApp>,
    cx: &mut Context<V>,
    work: impl FnOnce(&dyn MailBackend) -> anyhow::Result<()> + Send + 'static,
) {
    let backend = app.read(cx).backend().clone();
    let app = app.clone();
    cx.spawn(async move |_this, cx| {
        let outcome = cx
            .background_spawn(async move {
                match work(&*backend) {
                    Ok(()) => None,
                    Err(e) => Some((format!("{e:#}"), backend.list_accounts().ok())),
                }
            })
            .await;
        if let Some((error, accounts)) = outcome {
            app.update(cx, |app, cx| {
                if let Some(accounts) = accounts {
                    app.accounts = accounts;
                }
                app.toast(crate::i18n::t_args("error.action", &[("error", &error)]), cx);
                cx.notify();
            });
        }
    })
    .detach();
}
