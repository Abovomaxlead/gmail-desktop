//! The Forwarding & POP/IMAP tab: shows one account's read-only auto-forwarding status and lets the
//! user toggle IMAP and POP access. Server-first with optimistic toggles that roll back when the write
//! does not confirm; a missing Gmail settings scope shows the reconnect banner.

use gn_core::scope::SettingsOutcome;
use gn_core::{AutoForwardingStatus, BackendEvent, StoreScope};
use gpui_kit::*;

use super::banners::*;
use super::primitives::*;
use super::server::{run_bg, settings_account};
use crate::app::{MailApp, MailAppEvent};
use crate::i18n::{t, t_args};
use crate::theme::{pal, u};

type Loaded = (anyhow::Result<SettingsOutcome<AutoForwardingStatus>>, anyhow::Result<SettingsOutcome<bool>>, anyhow::Result<SettingsOutcome<bool>>);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Which {
    Imap,
    Pop,
}

pub struct ForwardingPanel {
    app: Entity<MailApp>,
    account: Option<(i64, String)>,
    /// Bumped per load so a slow response for a previous account is dropped.
    generation: u64,
    forwarding: Option<AutoForwardingStatus>,
    imap: Option<bool>,
    pop: Option<bool>,
    scope_error: bool,
    load_error: bool,
    _subs: Vec<Subscription>,
}

impl ForwardingPanel {
    pub fn new(app: Entity<MailApp>, cx: &mut Context<Self>) -> Self {
        let mut subs = vec![cx.observe(&app, |this, _, cx| this.sync(cx))];
        subs.push(cx.subscribe(&app, |this, _, ev: &MailAppEvent, cx| {
            // A finished reconnect rewrites the account row: refetch so the new scope shows up.
            if let MailAppEvent::Backend(BackendEvent::StoreChanged(e)) = ev
                && e.scope == StoreScope::Accounts
                && this.scope_error
            {
                this.reload(cx);
            }
        }));
        let mut this = Self { app, account: None, generation: 0, forwarding: None, imap: None, pop: None, scope_error: false, load_error: false, _subs: subs };
        this.sync(cx);
        this
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let account = settings_account(&self.app, cx).map(|a| (a.id, a.email));
        if account.as_ref().map(|a| a.0) != self.account.as_ref().map(|a| a.0) {
            self.account = account;
            self.reload(cx);
        } else if let (Some(cur), Some(new)) = (self.account.as_mut(), account) {
            cur.1 = new.1;
        }
        cx.notify();
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.forwarding = None;
        self.imap = None;
        self.pop = None;
        self.scope_error = false;
        self.load_error = false;
        let Some((id, _)) = self.account else {
            cx.notify();
            return;
        };
        let backend = self.app.read(cx).backend().clone();
        run_bg(
            cx,
            backend,
            move |b| -> Loaded { (b.get_auto_forwarding(id), b.get_imap(id), b.get_pop(id)) },
            move |this, (fwd, imap, pop), cx| {
                if this.generation != generation {
                    return;
                }
                let (Ok(fwd), Ok(imap), Ok(pop)) = (fwd, imap, pop) else {
                    // Non-scope failure (network drop, 5xx): offer a retry instead of leaving the toggles disabled.
                    this.load_error = true;
                    cx.notify();
                    return;
                };
                if matches!(fwd, SettingsOutcome::ScopeError) || matches!(imap, SettingsOutcome::ScopeError) || matches!(pop, SettingsOutcome::ScopeError) {
                    this.scope_error = true;
                } else {
                    this.forwarding = fwd.value();
                    this.imap = imap.value();
                    this.pop = pop.value();
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    fn reconnect(&mut self, cx: &mut Context<Self>) {
        if let Some((id, _)) = self.account {
            self.app.update(cx, |a, cx| a.reconnect_account(id, cx));
        }
    }

    /// Server-first toggle with optimistic revert-on-fail.
    fn toggle(&mut self, which: Which, cx: &mut Context<Self>) {
        let Some((id, _)) = self.account else { return };
        let current = match which {
            Which::Imap => self.imap,
            Which::Pop => self.pop,
        };
        let Some(current) = current else { return };
        let next = !current;
        self.set_local(which, Some(next));
        let backend = self.app.read(cx).backend().clone();
        let generation = self.generation;
        run_bg(
            cx,
            backend,
            move |b| match which {
                Which::Imap => b.set_imap(id, next),
                Which::Pop => b.set_pop(id, next),
            },
            move |this, res, cx| {
                if this.generation != generation {
                    return;
                }
                match res {
                    Ok(SettingsOutcome::Value(v)) => this.set_local(which, Some(v)),
                    Ok(SettingsOutcome::ScopeError) => {
                        this.set_local(which, Some(current));
                        this.scope_error = true;
                    }
                    Ok(SettingsOutcome::Unavailable) | Err(_) => this.set_local(which, Some(current)),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    fn set_local(&mut self, which: Which, v: Option<bool>) {
        match which {
            Which::Imap => self.imap = v,
            Which::Pop => self.pop = v,
        }
    }
}

fn forwarding_label(f: &AutoForwardingStatus) -> String {
    match (&f.email_address, f.enabled) {
        (Some(email), true) => t_args("forwarding.to", &[("email", email), ("disposition", f.disposition.as_deref().unwrap_or("leaveInInbox"))]),
        _ => t("forwarding.off"),
    }
}

impl Render for ForwardingPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let Some((_, email)) = self.account.clone() else {
            return tab_placeholder(t("placeholder.forwarding"), p).into_any_element();
        };
        let status = self.forwarding.as_ref().map_or_else(|| t("forwarding.off"), forwarding_label);
        let imap = self.imap;
        let pop = self.pop;
        let imap_toggle = toggle("imap-toggle", imap == Some(true), imap.is_none(), p).on_click(cx.listener(|this, _, _, cx| this.toggle(Which::Imap, cx)));
        let pop_toggle = toggle("pop-toggle", pop == Some(true), pop.is_none(), p).on_click(cx.listener(|this, _, _, cx| this.toggle(Which::Pop, cx)));
        div()
            .flex()
            .flex_col()
            .gap(u(4.0))
            .child(active_account_header(&email, p))
            .child(heading(t("forwarding.heading"), p))
            .when_scope_error(self.scope_error, &email, p, cx)
            .when_load_error(self.load_error, p, cx)
            .child(
                div()
                    .py(u(16.0))
                    .border_t_1()
                    .border_color(p.hairline)
                    .child(div().text_size(u(14.0)).text_color(p.text1).child(status))
                    .child(div().mt(u(4.0)).text_size(u(13.0)).text_color(p.text2).child(t("forwarding.readOnly"))),
            )
            .child(row(t("forwarding.imap.title"), t("forwarding.imap.desc"), imap_toggle, false, p))
            .child(row(t("forwarding.pop.title"), t("forwarding.pop.desc"), pop_toggle, false, p))
            .into_any_element()
    }
}

/// Conditional banner children for the panel's column.
trait BannerExt: Sized {
    fn when_scope_error(self, on: bool, email: &str, p: crate::theme::Palette, cx: &mut Context<ForwardingPanel>) -> Self;
    fn when_load_error(self, on: bool, p: crate::theme::Palette, cx: &mut Context<ForwardingPanel>) -> Self;
}

impl BannerExt for Div {
    fn when_scope_error(self, on: bool, email: &str, p: crate::theme::Palette, cx: &mut Context<ForwardingPanel>) -> Self {
        if !on {
            return self;
        }
        self.child(reconnect_banner(email, handler(|this: &mut ForwardingPanel, _, cx| this.reconnect(cx)), p, cx))
    }

    fn when_load_error(self, on: bool, p: crate::theme::Palette, cx: &mut Context<ForwardingPanel>) -> Self {
        if !on {
            return self;
        }
        self.child(load_error_strip("forwarding-retry", t("forwarding.loadError"), handler(|this: &mut ForwardingPanel, _, cx| this.reload(cx)), p, cx))
    }
}
