//! The General tab: one account's vacation responder, send-as signature and Gmail display language (all
//! server-first through the backend's Gmail-settings calls) plus the client-side undo-send window.
//! A missing settings scope flips a reconnect banner (the tab keeps rendering); a signature the server
//! cannot give falls back to the per-account cache, then the legacy global signature.
//!
//! The signature editor is native: a multi-line input in a Markdown-ish syntax with a live preview, saved
//! as HTML (see `signature`).

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use chrono::{Local, NaiveDate, TimeZone};
use gn_core::scope::{SettingsOutcome, SettingsScopeState};
use gn_core::settings::{SignatureSource, UndoSendSeconds, resolve_signature};
use gn_core::vacation::vacation_validate;
use gn_core::{BackendEvent, StoreScope, VacationSettings};
use gpui_kit::component::calendar::Date;
use gpui_kit::component::date_picker::{DatePicker, DatePickerEvent, DatePickerState};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::banners::*;
use super::primitives::*;
use super::server::{current_settings, run_bg_in, setting, settings_account};
use super::signature::{GMAIL_SIGNATURE_LIMIT, html_to_markdown, markdown_to_html, preview_document};
use crate::app::{MailApp, MailAppEvent};
use crate::html_render::Document;
use crate::html_render::render::{RenderEnv, render_document};
use crate::i18n::{t, t_args};
use crate::theme::{Palette, pal, u};

/// Common Gmail display-language locales (code, label). The setting edits the GMAIL server-side display
/// language only; the app's own UI language lives on the App tab.
const LOCALES: [(&str, &str); 9] = [
    ("en", "English (US)"),
    ("en-GB", "English (UK)"),
    ("nl", "Nederlands"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("pt-BR", "Português (Brasil)"),
    ("ja", "日本語"),
];

/// How long a "Saved" hint stays visible.
const SAVED_MS: u64 = 2500;

type Loaded = (
    anyhow::Result<SettingsOutcome<VacationSettings>>,
    anyhow::Result<SettingsOutcome<String>>,
    Option<String>,
    anyhow::Result<SettingsOutcome<String>>,
    Option<SettingsScopeState>,
);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flash {
    Vacation,
    Signature,
    Language,
}

pub struct GeneralPanel {
    app: Entity<MailApp>,
    account: Option<(i64, String)>,
    generation: u64,
    scope_ok: bool,
    load_error: bool,
    select: SelectState,

    vacation: VacationSettings,
    subject: Entity<InputState>,
    body: Entity<TextareaState>,
    start: Entity<DatePickerState>,
    end: Entity<DatePickerState>,
    vac_error: Option<String>,
    vac_saving: bool,
    vac_saved: bool,

    signature: Entity<TextareaState>,
    /// The HTML as last loaded/saved, kept so an unedited rich signature is never flattened by a save.
    sig_html: String,
    sig_loaded_md: String,
    sig_source: SignatureSource,
    sig_saving: bool,
    sig_saved: bool,
    preview: (String, Document),

    language: String,
    lang_saving: bool,
    lang_saved: bool,
    _subs: Vec<Subscription>,
}

fn ms_to_date(ms: Option<i64>) -> Option<NaiveDate> {
    chrono::DateTime::from_timestamp_millis(ms?).map(|d| d.with_timezone(&Local).date_naive())
}

fn date_to_ms(date: Option<NaiveDate>) -> Option<i64> {
    let midnight = date?.and_hms_opt(0, 0, 0)?;
    Local.from_local_datetime(&midnight).earliest().map(|d| d.timestamp_millis())
}

impl GeneralPanel {
    pub fn new(app: Entity<MailApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subject = cx.new(|cx| InputState::new(window, cx).placeholder(t("general.vacation.subject")));
        let body = cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 10).placeholder(t("general.vacation.message")));
        let signature = cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 12));
        let start = cx.new(|cx| DatePickerState::new(window, cx).date_format("%Y-%m-%d"));
        let end = cx.new(|cx| DatePickerState::new(window, cx).date_format("%Y-%m-%d"));

        let mut subs = Vec::new();
        subs.push(cx.observe_in(&app, window, |this, _, window, cx| this.sync(window, cx)));
        subs.push(cx.subscribe_in(&app, window, |this, _, ev: &MailAppEvent, window, cx| {
            // A finished reconnect rewrites the account row: refetch so a freshly granted scope shows up.
            if let MailAppEvent::Backend(BackendEvent::StoreChanged(e)) = ev
                && e.scope == StoreScope::Accounts
                && !this.scope_ok
            {
                this.reload(window, cx);
            }
        }));
        subs.push(cx.subscribe_in(&subject, window, |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.vacation.subject = input.read(cx).value().to_string();
            }
        }));
        subs.push(cx.subscribe_in(&body, window, |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.vacation.body_plain_text = input.read(cx).value().to_string();
            }
        }));
        subs.push(cx.subscribe_in(&signature, window, |_, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        }));
        subs.push(cx.subscribe_in(&start, window, |this, _, ev: &DatePickerEvent, _, cx| {
            let DatePickerEvent::Change(v) = ev;
            this.vacation.start_time = date_to_ms(v.start().map(|d| d.date()));
            cx.notify();
        }));
        subs.push(cx.subscribe_in(&end, window, |this, _, ev: &DatePickerEvent, _, cx| {
            let DatePickerEvent::Change(v) = ev;
            this.vacation.end_time = date_to_ms(v.start().map(|d| d.date()));
            cx.notify();
        }));

        let mut this = Self {
            app,
            account: None,
            generation: 0,
            scope_ok: true,
            load_error: false,
            select: SelectState::default(),
            vacation: VacationSettings::default(),
            subject,
            body,
            start,
            end,
            vac_error: None,
            vac_saving: false,
            vac_saved: false,
            signature,
            sig_html: String::new(),
            sig_loaded_md: String::new(),
            sig_source: SignatureSource::Server,
            sig_saving: false,
            sig_saved: false,
            preview: (String::new(), Document::default()),
            language: String::new(),
            lang_saving: false,
            lang_saved: false,
            _subs: subs,
        };
        this.sync(window, cx);
        this
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let account = settings_account(&self.app, cx).map(|a| (a.id, a.email));
        if account.as_ref().map(|a| a.0) != self.account.as_ref().map(|a| a.0) {
            self.account = account;
            self.reload(window, cx);
        } else if let (Some(cur), Some(new)) = (self.account.as_mut(), account) {
            cur.1 = new.1;
        }
        cx.notify();
    }

    /// Loads everything for the current account. The generation guards against a fast account switch
    /// resolving out of order.
    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.scope_ok = true;
        self.load_error = false;
        self.vac_error = None;
        let Some((id, _)) = self.account else {
            cx.notify();
            return;
        };
        let legacy = current_settings(&self.app, cx).signature;
        let backend = self.app.read(cx).backend().clone();
        run_bg_in(
            window,
            cx,
            backend,
            move |b| -> Loaded { (b.get_vacation(id), b.get_signature(id), b.get_signature_cache(id).ok().flatten(), b.get_language(id), b.gmail_settings_scope_state(id).ok()) },
            move |this, (vac, sig, cache, lang, _scope), window, cx| {
                if this.generation != generation {
                    return;
                }
                let (Ok(vac), Ok(sig), Ok(lang)) = (vac, sig, lang) else {
                    // A non-scope failure (network drop, 5xx): inline strip with Retry instead of dying silently.
                    this.load_error = true;
                    cx.notify();
                    return;
                };
                if [matches!(vac, SettingsOutcome::ScopeError), matches!(sig, SettingsOutcome::ScopeError), matches!(lang, SettingsOutcome::ScopeError)].contains(&true) {
                    this.scope_ok = false;
                }
                let vacation = vac.value().unwrap_or_default();
                this.apply_vacation(vacation, window, cx);
                let server = sig.value();
                let resolved = resolve_signature(server.as_deref(), cache.as_deref(), &legacy);
                this.apply_signature(resolved.value, window, cx);
                this.sig_source = resolved.source;
                this.language = lang.value().unwrap_or_default();
                cx.notify();
            },
        );
        cx.notify();
    }

    fn apply_vacation(&mut self, v: VacationSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.subject.update(cx, |s, cx| s.set_value(v.subject.clone(), window, cx));
        self.body.update(cx, |s, cx| s.set_value(v.body_plain_text.clone(), window, cx));
        let (s, e) = (ms_to_date(v.start_time), ms_to_date(v.end_time));
        self.start.update(cx, |p, cx| p.set_date(Date::Single(s), window, cx));
        self.end.update(cx, |p, cx| p.set_date(Date::Single(e), window, cx));
        self.vacation = v;
    }

    fn apply_signature(&mut self, html: String, window: &mut Window, cx: &mut Context<Self>) {
        let clean = gn_core::html::strip_active_markup(&html);
        let md = html_to_markdown(&clean);
        self.signature.update(cx, |s, cx| s.set_value(md.clone(), window, cx));
        self.sig_html = clean;
        self.sig_loaded_md = md;
    }

    fn flash(&mut self, which: Flash, cx: &mut Context<Self>) {
        match which {
            Flash::Vacation => self.vac_saved = true,
            Flash::Signature => self.sig_saved = true,
            Flash::Language => self.lang_saved = true,
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(SAVED_MS)).await;
            this.update(cx, |this, cx| {
                match which {
                    Flash::Vacation => this.vac_saved = false,
                    Flash::Signature => this.sig_saved = false,
                    Flash::Language => this.lang_saved = false,
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn reconnect(&mut self, cx: &mut Context<Self>) {
        if let Some((id, _)) = self.account {
            self.app.update(cx, |a, cx| a.reconnect_account(id, cx));
        }
    }

    fn save_vacation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, _)) = self.account else { return };
        if self.vac_saving {
            return;
        }
        if vacation_validate(&self.vacation).is_some() {
            let key = if self.vacation.body_plain_text.trim().is_empty() { "general.vacation.needMessage" } else { "general.vacation.badRange" };
            self.vac_error = Some(t(key));
            cx.notify();
            return;
        }
        self.vac_error = None;
        self.vac_saving = true;
        let v = self.vacation.clone();
        let backend = self.app.read(cx).backend().clone();
        let generation = self.generation;
        run_bg_in(
            window,
            cx,
            backend,
            move |b| b.set_vacation(id, v),
            move |this, res, window, cx| {
                this.vac_saving = false;
                if this.generation == generation {
                    match res {
                        Ok(SettingsOutcome::Value(saved)) => {
                            this.apply_vacation(saved, window, cx);
                            this.flash(Flash::Vacation, cx);
                        }
                        Ok(SettingsOutcome::ScopeError) => this.scope_ok = false,
                        Ok(SettingsOutcome::Unavailable) => {}
                        Err(e) => this.vac_error = Some(format!("{e:#}")),
                    }
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    fn save_signature(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, _)) = self.account else { return };
        if self.sig_saving {
            return;
        }
        let md = self.signature.read(cx).value().to_string();
        // An unedited signature is saved as loaded, so rich content the text editor cannot express survives.
        let html = if md == self.sig_loaded_md { self.sig_html.clone() } else { markdown_to_html(&md) };
        // Sanitise on save so no frame-active markup reaches Gmail or the offline cache.
        let html = gn_core::html::strip_active_markup(&html);
        self.sig_saving = true;
        let backend = self.app.read(cx).backend().clone();
        let generation = self.generation;
        run_bg_in(
            window,
            cx,
            backend,
            move |b| b.set_signature(id, &html),
            move |this, res, window, cx| {
                this.sig_saving = false;
                if this.generation == generation {
                    match res {
                        Ok(SettingsOutcome::Value(saved)) => {
                            let current = this.signature.read(cx).value().to_string();
                            let saved_md = html_to_markdown(&saved);
                            this.sig_html = saved;
                            this.sig_loaded_md = saved_md.clone();
                            if saved_md != current {
                                this.signature.update(cx, |s, cx| s.set_value(saved_md, window, cx));
                            }
                            this.sig_source = SignatureSource::Server;
                            this.flash(Flash::Signature, cx);
                        }
                        Ok(SettingsOutcome::ScopeError) => this.scope_ok = false,
                        // No primary send-as alias: nothing was written, leave the editor as-is.
                        Ok(SettingsOutcome::Unavailable) => {}
                        Err(e) => this.app.update(cx, |a, cx| a.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx)),
                    }
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    fn save_language(&mut self, code: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, _)) = self.account else { return };
        if self.lang_saving || !self.scope_ok {
            return;
        }
        // Optimistic; reverted when the write hits a scope gap.
        let previous = std::mem::replace(&mut self.language, code.to_string());
        self.lang_saving = true;
        let backend = self.app.read(cx).backend().clone();
        let generation = self.generation;
        run_bg_in(
            window,
            cx,
            backend,
            move |b| b.set_language(id, code),
            move |this, res, _window, cx| {
                this.lang_saving = false;
                if this.generation == generation {
                    match res {
                        Ok(SettingsOutcome::Value(saved)) => {
                            this.language = if saved.is_empty() { code.to_string() } else { saved };
                            this.flash(Flash::Language, cx);
                        }
                        Ok(SettingsOutcome::ScopeError) => {
                            this.language = previous;
                            this.scope_ok = false;
                        }
                        Ok(SettingsOutcome::Unavailable) | Err(_) => this.language = previous,
                    }
                }
                cx.notify();
            },
        );
        cx.notify();
    }
}

impl SelectHost for GeneralPanel {
    fn select_state(&mut self) -> &mut SelectState {
        &mut self.select
    }
}

fn saved_hint(show: bool, p: Palette) -> Option<Div> {
    show.then(|| div().text_size(u(13.0)).text_color(p.text2).child(t("common.saved")))
}

fn section_heading(text: String, p: Palette) -> Div {
    div().mt(u(28.0)).mb(u(12.0)).text_size(u(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.text2).child(text.to_uppercase())
}

fn field_label(text: String, p: Palette) -> Div {
    div().text_size(u(13.0)).text_color(p.text2).child(text)
}

impl Render for GeneralPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.select.begin_frame();
        let p = pal(cx);
        let Some((_, email)) = self.account.clone() else {
            return tab_placeholder(t("placeholder.general"), p).into_any_element();
        };
        let s = current_settings(&self.app, cx);
        let app = self.app.clone();
        let _ = window;

        // --- language ---
        let lang_known = LOCALES.iter().find(|(c, _)| *c == self.language);
        let lang_label = match lang_known {
            Some((_, l)) => (*l).to_string(),
            None if self.language.is_empty() => t("general.language.select"),
            None => t_args("general.language.current", &[("code", &self.language)]),
        };
        let lang_disabled = self.lang_saving || !self.scope_ok;
        let language = select(
            "gmail-language",
            self.select.is_open("gmail-language"),
            lang_label,
            LOCALES
                .iter()
                .map(|&(code, label)| {
                    Choice::new(label, self.language == code, handler(move |this: &mut Self, window, cx| this.save_language(code, window, cx)))
                })
                .collect(),
            false,
            p,
            cx,
        )
        .when(lang_disabled, |d| d.opacity(0.5).child(div().absolute().inset_0().occlude()));

        // --- signature ---
        let md = self.signature.read(cx).value().to_string();
        if self.preview.0 != md {
            self.preview = (md.clone(), preview_document(&md));
        }
        let html_len = markdown_to_html(&md).chars().count();
        let over_limit = html_len > GMAIL_SIGNATURE_LIMIT;
        let images = HashMap::new();
        let on_link: crate::html_render::render::LinkHandler = Rc::new(|url, _, _| {
            let _ = open::that(url);
        });
        let env = RenderEnv::new(&images, on_link, "signature-preview", p.accent);
        let preview = if md.trim().is_empty() { None } else { Some(render_document(&self.preview.1, &env)) };
        let sig_busy = self.sig_saving;

        // --- vacation ---
        let vac_on = self.vacation.enabled;
        let vac_toggle = toggle("vacation-toggle", vac_on, false, p).on_click(cx.listener(|this, _, _, cx| {
            this.vacation.enabled = !this.vacation.enabled;
            cx.notify();
        }));
        let contacts_only = check_row(
            "vacation-contacts",
            t("general.vacation.contactsOnly"),
            self.vacation.restrict_to_contacts,
            handler(|this: &mut Self, _, cx| {
                this.vacation.restrict_to_contacts = !this.vacation.restrict_to_contacts;
                cx.notify();
            }),
            p,
            cx,
        );
        let vac_busy = self.vac_saving;

        // --- undo send ---
        let undo_send = select(
            "undo-send",
            self.select.is_open("undo-send"),
            t_args("general.undoSend.seconds", &[("count", &s.undo_send_seconds.value().to_string())]),
            UndoSendSeconds::ALL
                .iter()
                .map(|&n| {
                    Choice::new(
                        t_args("general.undoSend.seconds", &[("count", &n.value().to_string())]),
                        s.undo_send_seconds == n,
                        setting(&app, move |s| s.undo_send_seconds = n),
                    )
                })
                .collect(),
            true,
            p,
            cx,
        );

        div()
            .flex()
            .flex_col()
            .child(active_account_header(&email, p).mb(u(20.0)))
            .when(!self.scope_ok, |d| d.child(reconnect_banner(&email, handler(|this: &mut Self, _, cx| this.reconnect(cx)), p, cx)))
            .when(self.load_error, |d| {
                d.child(load_error_strip("general-retry", t("general.loadError"), handler(|this: &mut Self, window, cx| this.reload(window, cx)), p, cx))
            })
            // Language
            .child(section_heading(t("general.language.heading"), p))
            .child(div().flex().flex_row().items_center().gap(u(12.0)).child(language).children(saved_hint(self.lang_saved, p)))
            .child(div().mt(u(8.0)).text_size(u(12.0)).text_color(p.text2).child(t_args("general.language.desc", &[("email", &email)])))
            // Signature
            .child(section_heading(t("general.signature.heading"), p))
            .child(Textarea::new(&self.signature).aria_label(t("signature.label")))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .gap(u(12.0))
                    .mt(u(6.0))
                    .text_size(u(12.0))
                    .text_color(if over_limit { rgb(0xe37400).into() } else { p.text3 })
                    .child(div().child(if over_limit { t("signature.tooLarge") } else { t("signature.syntaxHint") }))
                    .child(div().flex_none().child(t_args("signature.characters", &[("count", &html_len.to_string())]))),
            )
            .when_some(preview, |d, preview| {
                d.child(field_label(t("signature.preview"), p).mt(u(10.0)).mb(u(4.0))).child(
                    div().rounded(u(8.0)).border_1().border_color(p.hairline_strong).bg(rgb(0xffffff)).px(u(12.0)).py(u(10.0)).child(preview),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(12.0))
                    .mt(u(10.0))
                    .child(
                        save_pill("save-signature", if sig_busy { t("common.saving") } else { t("general.signature.save") }, sig_busy, p)
                            .on_click(cx.listener(|this, _, window, cx| this.save_signature(window, cx))),
                    )
                    .children(saved_hint(self.sig_saved, p))
                    .when(self.sig_source == SignatureSource::Legacy, |d| d.child(div().text_size(u(12.0)).text_color(p.text2).child(t("general.signature.localOnly"))))
                    .when(self.sig_source == SignatureSource::Cache, |d| d.child(div().text_size(u(12.0)).text_color(p.text2).child(t("general.signature.cached")))),
            )
            .child(div().mt(u(8.0)).text_size(u(12.0)).text_color(p.text2).child(t("general.signature.desc")))
            // Vacation responder
            .child(section_heading(t("general.vacation.heading"), p))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(u(24.0))
                    .child(div().text_size(u(14.0)).text_color(p.text1).child(t("general.vacation.autoReply")))
                    .child(vac_toggle),
            )
            .when(vac_on, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(u(14.0))
                        .mt(u(16.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(u(16.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(u(6.0))
                                        .child(field_label(t("general.vacation.firstDay"), p))
                                        .child(DatePicker::new(&self.start).cleanable(true).w(u(180.0))),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(u(6.0))
                                        .child(field_label(t("general.vacation.lastDay"), p))
                                        .child(DatePicker::new(&self.end).cleanable(true).w(u(180.0))),
                                ),
                        )
                        .child(Input::new(&self.subject))
                        .child(Textarea::new(&self.body))
                        .child(contacts_only),
                )
            })
            .children(self.vac_error.clone().map(|e| div().mt(u(12.0)).text_size(u(13.0)).text_color(p.danger).child(e)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(12.0))
                    .mt(u(16.0))
                    .child(
                        save_pill("save-vacation", if vac_busy { t("common.saving") } else { t("general.vacation.save") }, vac_busy, p)
                            .on_click(cx.listener(|this, _, window, cx| this.save_vacation(window, cx))),
                    )
                    .children(saved_hint(self.vac_saved, p)),
            )
            // Send
            .child(section_heading(t("general.send.heading"), p))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(u(24.0))
                    .child(
                        div()
                            .child(div().text_size(u(14.0)).text_color(p.text1).child(t("general.undoSend.title")))
                            .child(div().mt(u(2.0)).text_size(u(13.0)).text_color(p.text2).child(t("general.undoSend.desc"))),
                    )
                    .child(undo_send),
            )
            .into_any_element()
    }
}
