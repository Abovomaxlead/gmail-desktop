//! The interaction layer on top of the shell: header search, context menus, modals, keyboard
//! shortcuts, cross-account copy (drop bar, transfer strip) and the multi-account reconnect dialog.
//!
//! [`install`] wires everything to a `MailApp` before its first frame: it fills the search slot,
//! subscribes to the shell's `MailAppEvent`s, adds the [`Host`] overlay (which paints the one open
//! menu/modal, the drop bar and the transfer strip above the shell) and installs an app-level
//! keystroke interceptor. The interceptor is how modal keys (arrows, Enter, Escape) and the global
//! shortcuts work even while a text input holds focus: a consumed keystroke never reaches the input.

pub mod cheat_sheet;
pub mod confirm;
pub mod ctx_menu;
pub mod drag;
pub mod label_manager;
mod label_ops;
mod menus;
pub mod move_to;
pub mod overlay;
pub mod reconnect;
pub mod search;
pub mod shortcuts;
pub mod snooze;
mod transfers;
mod ui;

use std::collections::HashSet;
use std::rc::Rc;

use gn_core::reconnect_state::{disconnected_accounts, should_prompt_reconnect};
use gn_core::settings::ShortcutScheme;
use gn_core::shortcut_engine::PendingPrefix;
use gn_core::{BackendEvent, OutboxRow, StoreScope, TransferRow};
use gpui_kit::*;

use self::confirm::{ConfirmDialog, PromptDialog};
use self::label_manager::LabelManagerModal;
use self::overlay::{Overlay, OverlayEvent};
use self::reconnect::ReconnectDialog;
use self::search::SearchBar;
use self::snooze::SnoozePicker;
use crate::app::{MailApp, MailAppEvent};

type KeyFn = Rc<dyn Fn(&Keystroke, &mut Window, &mut App) -> bool>;

/// One open overlay: its view, how to forward keystrokes to it, and the subscription that closes it.
struct Active {
    view: AnyView,
    key: KeyFn,
    _sub: Subscription,
}

/// Paints and drives everything this module shows on top of the shell.
pub struct Host {
    app: Entity<MailApp>,
    search: Entity<SearchBar>,
    current: Option<Active>,
    reconnect: Option<Active>,
    /// Accounts the reconnect modal already prompted for ("Later" remembers the broken ones).
    prompted: HashSet<i64>,
    transfers: Vec<TransferRow>,
    outbox: Vec<OutboxRow>,
    pending: Option<PendingPrefix>,
    scheme: ShortcutScheme,
    _subs: Vec<Subscription>,
}

/// Wires the interaction layer to `app` (see the module docs). Call once, inside the window update
/// that owns `app`, before the first frame.
pub fn install(app: &Entity<MailApp>, window: &mut Window, cx: &mut App) {
    let search = cx.new(|cx| SearchBar::new(app.downgrade(), window, cx));
    let host = cx.new(|cx| Host::new(app.clone(), search.clone(), window, cx));
    app.update(cx, |app, cx| {
        app.set_search_slot(Some(search.into()), cx);
        app.add_overlay(host.clone().into(), cx);
    });
    let handle = window.window_handle();
    cx.intercept_keystrokes(move |ev, window, cx| {
        if window.window_handle() != handle {
            return;
        }
        if host.update(cx, |host, cx| host.on_keystroke(&ev.keystroke, window, cx)) {
            cx.stop_propagation();
        }
    })
    .detach();
}

impl Host {
    fn new(app: Entity<MailApp>, search: Entity<SearchBar>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut subs = vec![
            cx.subscribe_in(&app, window, |this, _, ev: &MailAppEvent, window, cx| this.on_app_event(ev, window, cx)),
            // Every shell change may add a disconnected account: the modal prompts once per account.
            cx.observe_in(&app, window, |this, _, window, cx| this.check_reconnect_prompt(window, cx)),
        ];
        // The drop bar appears when one of our drags starts.
        subs.push(cx.observe_global::<drag::ActiveDragKind>(|_, cx| cx.notify()));
        let scheme = app.read(cx).settings().shortcut_scheme;
        let mut host = Self {
            app,
            search,
            current: None,
            reconnect: None,
            prompted: HashSet::new(),
            transfers: Vec::new(),
            outbox: Vec::new(),
            pending: None,
            scheme,
            _subs: subs,
        };
        host.reload_transfers(cx);
        host.reload_outbox(cx);
        host
    }

    // --- overlay plumbing ----------------------------------------------------------------------------

    fn make_active<T, R>(
        &self,
        entity: Entity<T>,
        done: impl Fn(&mut Host, &R, &mut Window, &mut Context<Host>) + 'static,
        slot: fn(&mut Host) -> &mut Option<Active>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Active
    where
        T: Overlay + EventEmitter<OverlayEvent<R>>,
        R: 'static,
    {
        let key_entity = entity.clone();
        let sub = cx.subscribe_in(&entity, window, move |this, _, ev: &OverlayEvent<R>, window, cx| {
            // Close first so `done` may open a follow-up overlay.
            let closed = slot(this).take();
            match ev {
                OverlayEvent::Dismiss => {}
                OverlayEvent::Done(result) => done(this, result, window, cx),
            }
            drop(closed);
            cx.notify();
        });
        Active {
            view: entity.into(),
            key: Rc::new(move |ks, window, cx| key_entity.update(cx, |t, cx| t.on_key(ks, window, cx))),
            _sub: sub,
        }
    }

    /// Shows `entity` as the (single) open menu/modal; `done` runs with its result.
    pub(self) fn open<T, R>(
        &mut self,
        entity: Entity<T>,
        done: impl Fn(&mut Host, &R, &mut Window, &mut Context<Host>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) where
        T: Overlay + EventEmitter<OverlayEvent<R>>,
        R: 'static,
    {
        let active = self.make_active(entity, done, |h| &mut h.current, window, cx);
        self.current = Some(active);
        cx.notify();
    }

    pub(self) fn confirm(
        &mut self,
        message: String,
        danger: bool,
        ok: impl Fn(&mut Host, &mut Window, &mut Context<Host>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dialog = cx.new(|_| ConfirmDialog::new(message, danger));
        self.open(dialog, move |this, _: &(), window, cx| ok(this, window, cx), window, cx);
    }

    pub(self) fn prompt(
        &mut self,
        title: String,
        initial: &str,
        ok: impl Fn(&mut Host, &str, &mut Window, &mut Context<Host>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dialog = cx.new(|cx| PromptDialog::new(title, initial, window, cx));
        self.open(dialog, move |this, text: &String, window, cx| ok(this, text, window, cx), window, cx);
    }

    // --- shell events --------------------------------------------------------------------------------

    fn on_app_event(&mut self, ev: &MailAppEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            MailAppEvent::ThreadContextMenu { thread, position, .. } => self.open_thread_menu(thread.clone(), *position, window, cx),
            MailAppEvent::LabelContextMenu { account_id, label, position } => {
                self.open_label_menu(*account_id, label.clone(), *position, window, cx)
            }
            MailAppEvent::ManageLabels { .. } => {
                let app = self.app.clone();
                let modal = cx.new(|cx| LabelManagerModal::new(app, window, cx));
                self.open(modal, |_, _: &(), _, _| {}, window, cx);
            }
            MailAppEvent::SnoozeRequested { thread, position, .. } => {
                let id = thread.id.clone();
                let picker = cx.new(|cx| SnoozePicker::new(*position, window, cx));
                self.open(
                    picker,
                    move |this, at: &i64, _, cx| {
                        let (id, at) = (id.clone(), *at);
                        this.app.update(cx, move |app, cx| app.snooze_thread(&id, at, cx));
                    },
                    window,
                    cx,
                );
            }
            MailAppEvent::ReviewReconnect => self.open_reconnect(window, cx),
            MailAppEvent::AccountChanged(_) => self.reload_outbox(cx),
            MailAppEvent::Backend(BackendEvent::StoreChanged(ev)) => match ev.scope {
                StoreScope::Transfers => self.reload_transfers(cx),
                StoreScope::Outbox => self.reload_outbox(cx),
                _ => {}
            },
            _ => {}
        }
    }

    fn reload_transfers(&mut self, cx: &mut Context<Self>) {
        let backend = self.app.read(cx).backend().clone();
        cx.spawn(async move |this, cx| {
            let rows = cx.background_spawn(async move { backend.list_transfers() }).await;
            this.update(cx, |this, cx| {
                this.transfers = rows.unwrap_or_default();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The outbox of the active account: what `z` (undo send) may cancel.
    fn reload_outbox(&mut self, cx: &mut Context<Self>) {
        let app = self.app.read(cx);
        let (backend, Some(account)) = (app.backend().clone(), app.active_account()) else {
            self.outbox.clear();
            return;
        };
        cx.spawn(async move |this, cx| {
            let rows = cx.background_spawn(async move { backend.list_outbox(account) }).await;
            this.update(cx, |this, _| this.outbox = rows.unwrap_or_default()).ok();
        })
        .detach();
    }

    // --- reconnect dialog ----------------------------------------------------------------------------

    fn open_reconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.reconnect.is_some() {
            return;
        }
        let dialog = cx.new(|_| ReconnectDialog::new(self.app.downgrade()));
        let active = self.make_active(
            dialog,
            |this, _: &(), _, cx| {
                // "Later": the broken accounts are remembered so the modal stays shut until a different one drops out.
                let broken: Vec<i64> = disconnected_accounts(this.app.read(cx).accounts()).iter().map(|a| a.id).collect();
                this.prompted.extend(broken);
            },
            |h| &mut h.reconnect,
            window,
            cx,
        );
        self.reconnect = Some(active);
        cx.notify();
    }

    fn check_reconnect_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (broken, prompt) = {
            let accounts = self.app.read(cx).accounts();
            (!disconnected_accounts(accounts).is_empty(), should_prompt_reconnect(accounts, &self.prompted))
        };
        if !broken {
            // Everything is connected again: close the modal and forget the prompt set.
            self.prompted.clear();
            if self.reconnect.take().is_some() {
                cx.notify();
            }
        } else if prompt && self.reconnect.is_none() {
            self.open_reconnect(window, cx);
        }
    }

    // --- keystrokes ----------------------------------------------------------------------------------

    /// Entry of the app-level interceptor; returns whether the keystroke is consumed.
    fn on_keystroke(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // Modals own the keyboard: the topmost sees the key first and nothing underneath does.
        if let Some(active) = self.reconnect.as_ref().or(self.current.as_ref()) {
            let key = active.key.clone();
            return key(ks, window, cx);
        }
        if self.search.update(cx, |s, cx| s.has_focus(window, cx) && s.on_key(ks, window, cx)) {
            return true;
        }
        self.route_shortcut(ks, window, cx)
    }
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::pal(cx);
        let drop_bar = self.render_drop_bar(p, window, cx);
        let strip = self.render_transfer_strip(p, cx);
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .children(strip)
            .children(drop_bar)
            .children(self.current.as_ref().map(|a| deferred(a.view.clone()).with_priority(100)))
            .children(self.reconnect.as_ref().map(|a| deferred(a.view.clone()).with_priority(110)))
    }
}
