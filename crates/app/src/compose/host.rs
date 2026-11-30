//! The composer host: the one overlay view that owns every open composer and the outbox strip.
//!
//! * **Opening**: `MailAppEvent::Compose` (new mail, reply, forward, a reopened draft, a `mailto:` seed —
//!   the shell turns `BackendEvent::MailtoSeed` into that event) reads the account's cached send-as
//!   aliases and signature on a background thread, then opens a [`ComposerView`]. A reply to the thread on
//!   screen becomes the **inline** composer (`MailApp::set_inline_composer`), everything else a floating
//!   window docked bottom-right; several can be open at once (they stack leftwards, like Gmail). When
//!   the open thread changes, an inline composer moves to the floating stack so it never shows under an
//!   unrelated conversation. Opening a draft that is already open just brings it to the front.
//! * **Account context**: aliases and the live Gmail signature are refreshed from the server in the
//!   background (`list_send_as`, `get_signature`); open composers get the fresh alias list, later ones
//!   the fresh signature. The signature ladder is `resolve_signature`: the default alias's own signature,
//!   then the cached/live account signature, then the legacy global one (plain text, escaped).
//! * **Outbox strip** (bottom-left): "Sending… Undo" while a message is inside its undo window
//!   (`cancel_outbox` reopens it in a composer), failed ones with Retry / Discard. See [`super::outbox`].
//!
//! [`is_open`], [`can_undo_send`] and [`undo_send`] are the hooks for the keyboard shortcuts.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gn_core::reply::payload_to_seed;
use gn_core::send_as::{SendAsAlias, default_alias, find_alias};
use gn_core::settings::{SignatureSource, resolve_signature};
use gn_core::undo_send::undo_target;
use gn_core::{BackendEvent, ComposeSeed, MailBackend, OutboxRow, OutboxState, StoreScope};
use gpui_kit::*;

use super::composer::{ComposerEvent, ComposerInit, ComposerView};
use super::markdown::escape_html;
use crate::app::{MailApp, MailAppEvent};
use crate::i18n::t_args;
use crate::theme::u;

/// Aliases and signature of one account, as last read.
#[derive(Default, Clone)]
struct AccountCtx {
    aliases: Vec<SendAsAlias>,
    /// The account signature (live from Gmail, else the cache), as HTML.
    signature: Option<String>,
}

/// The signature a blank new message starts with, or `None` when it would be empty.
pub fn new_message_signature(aliases: &[SendAsAlias], account_email: &str, account_signature: Option<&str>, legacy: &str) -> Option<String> {
    // The signature belongs to the address we send FROM, so the default alias's own signature outranks
    // the primary-alias value the account signature holds. No alias list (no scope / offline / consumer
    // account) leaves the cache -> legacy ladder untouched.
    let server = if aliases.is_empty() { None } else { find_alias(aliases, &default_alias(aliases, account_email)).map(|a| a.signature) };
    let resolved = resolve_signature(server.as_deref(), account_signature, legacy);
    if resolved.value.trim().is_empty() {
        return None;
    }
    Some(match resolved.source {
        SignatureSource::Legacy => escape_html(&resolved.value).replace('\n', "<br>"),
        _ => resolved.value,
    })
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub struct ComposeHost {
    pub(super) app: Entity<MailApp>,
    backend: Arc<dyn MailBackend>,
    window: AnyWindowHandle,
    pub(super) floating: Vec<Entity<ComposerView>>,
    pub(super) inline: Option<Entity<ComposerView>>,
    ctx: HashMap<i64, AccountCtx>,
    pub(super) outbox: Vec<OutboxRow>,
    outbox_account: Option<i64>,
    pub(super) now: i64,
    ticker: Option<Task<()>>,
    composer_subs: Vec<(EntityId, Subscription)>,
    _subs: Vec<Subscription>,
}

/// Lets shortcut code reach the host without holding the entity.
struct HostHandle(WeakEntity<ComposeHost>);

impl Global for HostHandle {}

pub(super) fn register(host: &Entity<ComposeHost>, cx: &mut App) {
    cx.set_global(HostHandle(host.downgrade()));
}

fn host(cx: &App) -> Option<Entity<ComposeHost>> {
    cx.try_global::<HostHandle>().and_then(|h| h.0.upgrade())
}

/// Whether any composer is open (the keyboard shortcuts stand down while one is).
pub fn is_open(cx: &App) -> bool {
    host(cx).is_some_and(|h| {
        let h = h.read(cx);
        !h.floating.is_empty() || h.inline.is_some()
    })
}

/// Whether "undo send" would cancel something right now (a message still inside its undo window).
pub fn can_undo_send(cx: &App) -> bool {
    host(cx).is_some_and(|h| {
        let h = h.read(cx);
        undo_target(&h.outbox, now_ms()).is_some()
    })
}

/// Cancels the most recent message still inside its undo window and reopens it in a composer. Returns
/// whether there was one.
pub fn undo_send(cx: &mut App) -> bool {
    let Some(host) = host(cx) else { return false };
    let target = undo_target(&host.read(cx).outbox, now_ms()).map(|r| (r.account_id, r.id));
    let Some((account, id)) = target else { return false };
    host.update(cx, |h, cx| h.cancel_outbox(account, id, cx));
    true
}

impl ComposeHost {
    pub fn new(app: Entity<MailApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let backend = app.read(cx).backend().clone();
        let subs = vec![
            cx.subscribe_in(&app, window, |this: &mut Self, _, ev: &MailAppEvent, window, cx| match ev {
                MailAppEvent::Compose { account_id, seed } => this.open(*account_id, seed.clone(), window, cx),
                MailAppEvent::AccountChanged(Some(id)) => {
                    this.reload_outbox(*id, cx);
                    this.refresh_ctx(*id, cx);
                }
                MailAppEvent::AccountChanged(None) => {
                    this.outbox.clear();
                    this.outbox_account = None;
                    cx.notify();
                }
                MailAppEvent::Backend(BackendEvent::StoreChanged(e)) if e.scope == StoreScope::Outbox => {
                    if let Some(active) = this.app.read(cx).active_account()
                        && e.account_id.is_none_or(|a| a == active)
                    {
                        this.reload_outbox(active, cx);
                    }
                }
                _ => {}
            }),
            cx.observe(&app, |this, _, cx| this.sync_inline(cx)),
        ];
        let mut host = Self {
            app,
            backend,
            window: window.window_handle(),
            floating: Vec::new(),
            inline: None,
            ctx: HashMap::new(),
            outbox: Vec::new(),
            outbox_account: None,
            now: now_ms(),
            ticker: None,
            composer_subs: Vec::new(),
            _subs: subs,
        };
        if let Some(active) = host.app.read(cx).active_account() {
            host.reload_outbox(active, cx);
            host.refresh_ctx(active, cx);
        }
        host
    }

    // --- account context -----------------------------------------------------------------------------

    /// Refreshes aliases and the live signature from Gmail; a failure keeps what the cache held.
    fn refresh_ctx(&mut self, account: i64, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let fresh = cx
                .background_spawn(async move {
                    let aliases = backend.list_send_as(account).ok().and_then(|o| o.value());
                    let signature = backend.get_signature(account).ok().and_then(|o| o.value());
                    (aliases, signature)
                })
                .await;
            this.update(cx, |this, cx| {
                let entry = this.ctx.entry(account).or_default();
                if let Some(aliases) = fresh.0 {
                    entry.aliases = aliases.clone();
                    for c in this.floating.iter().chain(this.inline.iter()) {
                        if c.read(cx).account_id() == account {
                            c.update(cx, |c, cx| c.set_aliases(aliases.clone(), cx));
                        }
                    }
                }
                if let Some(sig) = fresh.1 {
                    entry.signature = Some(sig);
                }
            })
            .ok();
        })
        .detach();
    }

    // --- opening -------------------------------------------------------------------------------------

    /// Opens a composer for `account_id` seeded with `seed`.
    pub fn open(&mut self, account_id: i64, seed: ComposeSeed, window: &mut Window, cx: &mut Context<Self>) {
        // A draft already open in a composer is brought to the front instead of opened twice.
        if let Some(id) = seed.draft_id.as_deref()
            && let Some(existing) = self.floating.iter().chain(self.inline.iter()).find(|c| c.read(cx).draft_id() == Some(id)).cloned()
        {
            existing.update(cx, |c, cx| c.show(window, cx));
            return;
        }
        let (open_thread, legacy, email) = {
            let app = self.app.read(cx);
            (
                app.open_thread_id().map(str::to_string),
                app.settings().signature.clone(),
                app.accounts().iter().find(|a| a.id == account_id).map(|a| a.email.clone()).unwrap_or_default(),
            )
        };
        let inline = seed.thread_id.is_some() && seed.thread_id == open_thread && self.app.read(cx).active_account() == Some(account_id);
        let known = self.ctx.get(&account_id).cloned().unwrap_or_default();
        let backend = self.backend.clone();
        let app = self.app.downgrade();
        cx.spawn_in(window, async move |this, cx| {
            let (cached_aliases, cached_signature) = cx
                .background_spawn({
                    let backend = backend.clone();
                    async move {
                        let aliases = backend.get_send_as_cache(account_id).unwrap_or_default();
                        let signature = backend.get_signature_cache(account_id).ok().flatten();
                        (aliases, signature)
                    }
                })
                .await;
            let aliases = if known.aliases.is_empty() { cached_aliases } else { known.aliases };
            let signature = known.signature.or(cached_signature);
            this.update_in(cx, |this, window, cx| {
                let default_from = default_alias(&aliases, &email);
                let new_signature = new_message_signature(&aliases, &email, signature.as_deref(), &legacy);
                let init = ComposerInit {
                    account_id,
                    account_email: email,
                    aliases,
                    new_signature,
                    default_from,
                    seed,
                    inline,
                    app,
                    backend,
                };
                this.install_composer(init, window, cx);
            })
            .ok();
        })
        .detach();
        self.refresh_ctx(account_id, cx);
    }

    fn install_composer(&mut self, init: ComposerInit, window: &mut Window, cx: &mut Context<Self>) {
        let inline = init.inline;
        let view = cx.new(|cx| ComposerView::new(init, window, cx));
        let sub = cx.subscribe(&view, |this: &mut Self, view, ev: &ComposerEvent, cx| match ev {
            ComposerEvent::Closed => this.remove(view.entity_id(), cx),
        });
        self.composer_subs.push((view.entity_id(), sub));
        if inline {
            // One inline composer: a new reply replaces the old one (whose draft is saved on close).
            if let Some(old) = self.inline.take() {
                old.update(cx, |c, cx| c.close(cx));
            }
            self.inline = Some(view.clone());
            self.app.update(cx, |app, cx| app.set_inline_composer(Some(view.into()), cx));
        } else {
            self.floating.push(view);
        }
        self.publish_open();
        cx.notify();
    }

    fn remove(&mut self, id: EntityId, cx: &mut Context<Self>) {
        self.composer_subs.retain(|(e, _)| *e != id);
        self.floating.retain(|c| c.entity_id() != id);
        if self.inline.as_ref().is_some_and(|c| c.entity_id() == id) {
            self.inline = None;
            self.app.update(cx, |app, cx| app.set_inline_composer(None, cx));
        }
        self.publish_open();
        cx.notify();
    }

    /// An inline composer belongs under its own conversation: when another thread (or none) is open it
    /// moves to the floating stack, state intact.
    fn sync_inline(&mut self, cx: &mut Context<Self>) {
        let Some(inline) = self.inline.clone() else { return };
        let open = self.app.read(cx).open_thread_id().map(str::to_string);
        if inline.read(cx).thread_id() == open.as_deref() {
            return;
        }
        inline.update(cx, |c, cx| {
            c.inline = false;
            cx.notify();
        });
        self.inline = None;
        self.floating.push(inline);
        self.app.update(cx, |app, cx| app.set_inline_composer(None, cx));
        cx.notify();
    }

    /// Tells the shortcut layer whether any composer is open, so letters typed there never trigger actions.
    fn publish_open(&self) {
        crate::interactions::shortcuts::set_composer_open(!self.floating.is_empty() || self.inline.is_some());
    }

    // --- outbox --------------------------------------------------------------------------------------

    pub(super) fn reload_outbox(&mut self, account: i64, cx: &mut Context<Self>) {
        self.outbox_account = Some(account);
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let rows = cx.background_spawn(async move { backend.list_outbox(account) }).await;
            this.update(cx, |this, cx| {
                if this.outbox_account != Some(account) {
                    return;
                }
                if let Ok(rows) = rows {
                    this.outbox = rows.into_iter().filter(|r| r.state != OutboxState::Sent).collect();
                    this.now = now_ms();
                    this.start_ticker(cx);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn counting_down(&self) -> bool {
        self.outbox.iter().any(|o| o.state == OutboxState::Pending && o.next_attempt_at > self.now)
    }

    /// Ticks once a second while a message is inside its undo window, so the countdown moves.
    fn start_ticker(&mut self, cx: &mut Context<Self>) {
        self.ticker = None;
        if !self.counting_down() {
            return;
        }
        self.ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let more = this.update(cx, |this, cx| {
                    this.now = now_ms();
                    cx.notify();
                    this.counting_down()
                });
                if !matches!(more, Ok(true)) {
                    break;
                }
            }
        }));
    }

    /// Undo send: cancels the queued message and reopens it for editing.
    pub(super) fn cancel_outbox(&mut self, account: i64, id: i64, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        let window = self.window;
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { backend.cancel_outbox(account, id) }).await;
            match result {
                Ok(Some(payload)) => {
                    let seed = payload_to_seed(&payload);
                    cx.update_window(window, |_, window, cx| {
                        this.update(cx, |this, cx| this.open(account, seed, window, cx)).ok();
                    })
                    .ok();
                }
                // Already on its way out: nothing to take back.
                Ok(None) => {}
                Err(e) => {
                    log::warn!("undo send failed: {e:#}");
                    this.update(cx, |this, cx| {
                        this.app.update(cx, |app, cx| app.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx));
                    })
                    .ok();
                }
            }
        })
        .detach();
    }

    pub(super) fn retry_outbox(&mut self, account: i64, id: i64, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        cx.background_spawn(async move {
            if let Err(e) = backend.retry_outbox(account, id) {
                log::warn!("retry send failed: {e:#}");
            }
        })
        .detach();
    }

    pub(super) fn discard_outbox(&mut self, account: i64, id: i64, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        cx.background_spawn(async move {
            if let Err(e) = backend.discard_outbox(account, id) {
                log::warn!("discard send failed: {e:#}");
            }
        })
        .detach();
    }

    /// Where the bottom-left stack starts: above the shell's toast when one is showing.
    pub(super) fn strip_bottom(&self, cx: &App) -> Pixels {
        u(if self.app.read(cx).toast.is_some() { 88.0 } else { 24.0 }).to_pixels(px(16.0))
    }
}


impl Render for ComposeHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::pal(cx);
        let (maximized, docked): (Vec<_>, Vec<_>) = self.floating.iter().cloned().partition(|c| c.read(cx).is_maximized());
        // Docked windows stack leftwards from the bottom-right corner, as in Gmail.
        let dock = div().absolute().top_0().bottom_0().right(u(60.0)).flex().flex_row_reverse().items_end().gap(u(12.0)).children(docked.into_iter().rev());
        let full = maximized.into_iter().map(|c| div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(c));
        let modals: Vec<AnyView> = self.floating.iter().chain(self.inline.iter()).filter_map(|c| c.read(cx).modal_view()).collect();
        // A full-window layer that never blocks the shell: only its children take mouse input.
        div().absolute().top_0().left_0().size_full().child(dock).children(full).children(self.render_outbox(p, cx)).children(modals)
    }
}

#[cfg(test)]
mod tests {
    use super::{SendAsAlias, new_message_signature};

    fn alias(email: &str, primary: bool, signature: &str) -> SendAsAlias {
        SendAsAlias { email: email.into(), display_name: String::new(), is_primary: primary, is_default: primary, verified: true, signature: signature.into() }
    }

    #[test]
    fn default_alias_signature_outranks_the_account_signature() {
        let aliases = [alias("me@x.com", true, "<b>alias</b>")];
        assert_eq!(new_message_signature(&aliases, "me@x.com", Some("<i>account</i>"), "legacy").as_deref(), Some("<b>alias</b>"));
    }

    #[test]
    fn without_aliases_the_cache_then_the_legacy_signature_apply() {
        assert_eq!(new_message_signature(&[], "me@x.com", Some("<i>cached</i>"), "legacy").as_deref(), Some("<i>cached</i>"));
        assert_eq!(new_message_signature(&[], "me@x.com", None, "a <b>\nc").as_deref(), Some("a &lt;b&gt;<br>c"));
    }

    #[test]
    fn an_empty_server_signature_is_a_real_value_and_wins() {
        let aliases = [alias("me@x.com", true, "")];
        assert_eq!(new_message_signature(&aliases, "me@x.com", Some("<i>cached</i>"), "legacy"), None);
        assert_eq!(new_message_signature(&[], "me@x.com", None, "  "), None);
    }
}
