//! The App tab: this desktop app's own preferences — auto-start, default mail client, notification click
//! behaviour, app language, do-not-disturb and quiet hours, the marketing-notification filter, keyboard
//! shortcuts (enable, scheme, "Customize…" which asks the host to open the shortcut editor) and About.

use chrono::NaiveTime;
use gn_core::settings::{AppLanguage, NotifClick, QuietHours, ShortcutScheme};
use gpui_kit::component::time_field::{TimeField, TimeFieldEvent, TimeFieldState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::about::about_section;
use super::primitives::*;
use super::server::{current_settings, run_bg, setting};
use crate::app::MailApp;
use crate::i18n::t;
use crate::icon_data as ic;
use crate::theme::{Palette, pal, u};
use crate::views::widgets::icon;

/// Asks the host to open the shortcut editor modal.
pub struct CustomizeShortcuts;

impl EventEmitter<CustomizeShortcuts> for AppPanel {}

pub struct AppPanel {
    app: Entity<MailApp>,
    select: SelectState,
    /// Live OS state (not a stored setting); `None` while the first check is in flight.
    default_mail: Option<bool>,
    show_older: bool,
    quiet_start: Entity<TimeFieldState>,
    quiet_end: Entity<TimeFieldState>,
    _subs: Vec<Subscription>,
}

fn parse_hm(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s, "%H:%M").ok()
}

fn fmt_hm(t: NaiveTime) -> String {
    t.format("%H:%M").to_string()
}

impl AppPanel {
    pub fn new(app: Entity<MailApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let quiet = current_settings(&app, cx).quiet_hours;
        let start_time = parse_hm(&quiet.start).unwrap_or(NaiveTime::from_hms_opt(22, 0, 0).unwrap_or_default());
        let end_time = parse_hm(&quiet.end).unwrap_or(NaiveTime::from_hms_opt(8, 0, 0).unwrap_or_default());
        let quiet_start = cx.new(|cx| {
            let mut s = TimeFieldState::new(window, cx);
            s.set_time(start_time, window, cx);
            s
        });
        let quiet_end = cx.new(|cx| {
            let mut s = TimeFieldState::new(window, cx);
            s.set_time(end_time, window, cx);
            s
        });
        let mut subs = Vec::new();
        subs.push(cx.observe_in(&app, window, |this, _, window, cx| {
            // Keep the pickers in step with settings changed elsewhere (e.g. loaded after startup).
            let q = current_settings(&this.app, cx).quiet_hours;
            for (state, value) in [(&this.quiet_start, &q.start), (&this.quiet_end, &q.end)] {
                if let Some(time) = parse_hm(value)
                    && state.read(cx).time() != time
                {
                    state.update(cx, |s, cx| s.set_time(time, window, cx));
                }
            }
            cx.notify();
        }));
        subs.push(cx.subscribe(&quiet_start, |this, _, ev: &TimeFieldEvent, cx| {
            let TimeFieldEvent::Change(time) = ev;
            this.set_quiet(cx, |q| q.start = fmt_hm(*time));
        }));
        subs.push(cx.subscribe(&quiet_end, |this, _, ev: &TimeFieldEvent, cx| {
            let TimeFieldEvent::Change(time) = ev;
            this.set_quiet(cx, |q| q.end = fmt_hm(*time));
        }));
        let this = Self { app, select: SelectState::default(), default_mail: None, show_older: false, quiet_start, quiet_end, _subs: subs };
        let backend = this.app.read(cx).backend().clone();
        run_bg(
            cx,
            backend,
            |b| b.is_default_mail_app(),
            |this, res, cx| {
                this.default_mail = Some(res.unwrap_or(false));
                cx.notify();
            },
        );
        this
    }

    fn set_quiet(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut QuietHours)) {
        let mut next = current_settings(&self.app, cx).quiet_hours;
        change(&mut next);
        self.app.update(cx, |a, cx| a.update_settings(move |s| s.quiet_hours = next, cx));
    }

    fn set_default(&mut self, cx: &mut Context<Self>) {
        if self.default_mail != Some(false) {
            return;
        }
        let backend = self.app.read(cx).backend().clone();
        run_bg(
            cx,
            backend,
            |b| b.set_default_mail_app(),
            |this, res, cx| {
                match res {
                    Ok(now) => this.default_mail = Some(now),
                    Err(e) => this.app.update(cx, |a, cx| a.toast(crate::i18n::t_args("error.action", &[("error", &format!("{e:#}"))]), cx)),
                }
                cx.notify();
            },
        );
    }
}

impl SelectHost for AppPanel {
    fn select_state(&mut self) -> &mut SelectState {
        &mut self.select
    }
}

fn switch(id: &'static str, on: bool, change: Handler<AppPanel>, p: Palette, cx: &mut Context<AppPanel>) -> Stateful<Div> {
    toggle(id, on, false, p).on_click(on_click_handler(change, cx))
}

impl Render for AppPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.select.begin_frame();
        let p = pal(cx);
        let s = current_settings(&self.app, cx);
        let app = self.app.clone();
        type C = Choice<AppPanel>;

        let default_btn: AnyElement = match self.default_mail {
            Some(true) => done_pill("default-mail", p).child(t("app.defaultMail.default")).child(icon(ic::CHECK, 14.0).text_color(p.accent)).into_any_element(),
            other => outline_pill("default-mail", t("app.defaultMail.setDefault"), other.is_none(), p)
                .on_click(cx.listener(|this, _, _, cx| this.set_default(cx)))
                .into_any_element(),
        };

        let notif_click = select(
            "notif-click",
            self.select.is_open("notif-click"),
            t(match s.notif_click {
                NotifClick::Open => "app.notifClick.open",
                NotifClick::Focus => "app.notifClick.focus",
            }),
            [(NotifClick::Open, "app.notifClick.open"), (NotifClick::Focus, "app.notifClick.focus")]
                .iter()
                .map(|&(v, k)| C::new(t(k), s.notif_click == v, setting(&app, move |s| s.notif_click = v)))
                .collect(),
            true,
            p,
            cx,
        );
        let language = select(
            "app-language",
            self.select.is_open("app-language"),
            t(match s.app_language {
                AppLanguage::En => "app.language.en",
                AppLanguage::Nl => "app.language.nl",
            }),
            [(AppLanguage::En, "app.language.en"), (AppLanguage::Nl, "app.language.nl")]
                .iter()
                .map(|&(v, k)| C::new(t(k), s.app_language == v, setting(&app, move |s| s.app_language = v)))
                .collect(),
            true,
            p,
            cx,
        );
        let scheme = select(
            "shortcut-scheme",
            self.select.is_open("shortcut-scheme"),
            t(match s.shortcut_scheme {
                ShortcutScheme::Gmail => "app.scheme.gmail",
                ShortcutScheme::Outlook => "app.scheme.outlook",
            }),
            [(ShortcutScheme::Gmail, "app.scheme.gmail"), (ShortcutScheme::Outlook, "app.scheme.outlook")]
                .iter()
                .map(|&(v, k)| C::new(t(k), s.shortcut_scheme == v, setting(&app, move |s| s.shortcut_scheme = v)))
                .collect(),
            true,
            p,
            cx,
        );

        let quiet_on = s.quiet_hours.enabled;
        let quiet = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(u(16.0))
            .flex_none()
            .when(quiet_on, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(u(8.0))
                        .child(TimeField::new(&self.quiet_start))
                        .child(div().text_size(u(13.0)).text_color(p.text2).child(t("app.quietHours.to")))
                        .child(TimeField::new(&self.quiet_end)),
                )
            })
            .child(switch(
                "quiet-hours",
                quiet_on,
                handler({
                    let app = app.clone();
                    move |_: &mut AppPanel, _, cx| {
                        let on = !app.read(cx).settings().quiet_hours.enabled;
                        app.update(cx, |a, cx| a.update_settings(move |s| s.quiet_hours.enabled = on, cx));
                    }
                }),
                p,
                cx,
            ));

        let customize = outline_pill("customize-shortcuts", t("app.customizeShortcuts.button"), false, p).on_click(cx.listener(|_, _, _, cx| cx.emit(CustomizeShortcuts)));
        let about = about_section(
            self.show_older,
            cx.listener(|this, _, _, cx| {
                this.show_older = true;
                cx.notify();
            }),
            p,
        );

        div()
            .flex()
            .flex_col()
            .child(row(t("app.autoStart.title"), t("app.autoStart.desc"), switch("auto-start", s.auto_start, setting(&app, |s| s.auto_start = !s.auto_start), p, cx), false, p))
            .child(row(t("app.defaultMail.title"), t("app.defaultMail.desc"), default_btn, false, p))
            .child(row(t("app.notifClick.title"), t("app.notifClick.desc"), notif_click, false, p))
            .child(row(t("app.language.title"), t("app.language.desc"), language, false, p))
            .child(heading(t("app.notifications"), p))
            .child(row(t("app.dnd.title"), t("app.dnd.desc"), switch("dnd", s.dnd, setting(&app, |s| s.dnd = !s.dnd), p, cx), false, p))
            .child(row(t("app.quietHours.title"), t("app.quietHours.desc"), quiet, false, p))
            .child(row(
                t("app.notifyMarketing.title"),
                t("app.notifyMarketing.desc"),
                switch("notify-marketing", s.notify_marketing, setting(&app, |s| s.notify_marketing = !s.notify_marketing), p, cx),
                false,
                p,
            ))
            .child(row(t("app.shortcuts.title"), t("app.shortcuts.desc"), switch("shortcuts-enabled", s.shortcuts, setting(&app, |s| s.shortcuts = !s.shortcuts), p, cx), false, p))
            .child(row(t("app.scheme.title"), t("app.scheme.desc"), scheme, false, p))
            .child(row(t("app.customizeShortcuts.title"), t("app.customizeShortcuts.desc"), customize, false, p))
            .child(about)
    }
}
