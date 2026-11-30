//! The Settings screen (port of `SettingsView.tsx` and `settings/*`): a full-page tabbed view installed
//! into `MailApp`'s settings slot. Tabs: General, Labels, Inbox, Accounts, Filters & Blocked,
//! Forwarding & POP/IMAP, Appearance, App; each is its own entity under this module. Changes go through
//! `MailApp::update_settings` (live) or the backend's account/Gmail-settings calls.
//!
//! [`install`] fills `set_settings_slot` and opens the screen on `MailAppEvent::OpenSettings`.
//! `SettingsView` also hosts the shortcut-editor modal the App tab asks for.

mod about;
mod accounts;
mod app_tab;
mod appearance;
mod banners;
mod filters;
mod forwarding;
mod general;
mod inbox;
mod layout_controls;
mod primitives;
mod server;
mod shortcut_editor;
mod signature;

use gn_core::view::View;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{MailApp, MailAppEvent};
use crate::i18n::t;
use crate::interactions::label_manager::LabelManagerBody;
use crate::theme::{pal, u};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    General,
    Labels,
    Inbox,
    Accounts,
    Filters,
    Forwarding,
    Appearance,
    App,
}

impl Tab {
    const ALL: [Tab; 8] = [Tab::General, Tab::Labels, Tab::Inbox, Tab::Accounts, Tab::Filters, Tab::Forwarding, Tab::Appearance, Tab::App];

    fn label_key(self) -> &'static str {
        match self {
            Tab::General => "settings.tab.general",
            Tab::Labels => "settings.tab.labels",
            Tab::Inbox => "settings.tab.inbox",
            Tab::Accounts => "settings.tab.accounts",
            Tab::Filters => "settings.tab.filters",
            Tab::Forwarding => "settings.tab.forwarding",
            Tab::Appearance => "settings.tab.appearance",
            Tab::App => "settings.tab.app",
        }
    }
}

pub struct SettingsView {
    app: Entity<MailApp>,
    tab: Tab,
    scroll: ScrollHandle,
    general: Entity<general::GeneralPanel>,
    labels: Entity<LabelManagerBody>,
    inbox: Entity<inbox::InboxPanel>,
    accounts: Entity<accounts::AccountsPanel>,
    filters: Entity<filters::FiltersPanel>,
    forwarding: Entity<forwarding::ForwardingPanel>,
    appearance: Entity<appearance::AppearancePanel>,
    app_tab: Entity<app_tab::AppPanel>,
    shortcut_editor: Option<Entity<shortcut_editor::ShortcutEditor>>,
    _subs: Vec<Subscription>,
}

impl SettingsView {
    fn new(app: &Entity<MailApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let general = cx.new(|cx| general::GeneralPanel::new(app.clone(), window, cx));
        let labels = cx.new(|cx| LabelManagerBody::new(app.clone(), window, cx));
        let inbox = cx.new(|cx| inbox::InboxPanel::new(app.clone(), cx));
        let accounts = cx.new(|cx| accounts::AccountsPanel::new(app.clone(), cx));
        let filters = cx.new(|cx| filters::FiltersPanel::new(app.clone(), window, cx));
        let forwarding = cx.new(|cx| forwarding::ForwardingPanel::new(app.clone(), cx));
        let appearance = cx.new(|cx| appearance::AppearancePanel::new(app.clone(), cx));
        let app_tab = cx.new(|cx| app_tab::AppPanel::new(app.clone(), window, cx));
        let subs = vec![cx.subscribe_in(&app_tab, window, |this, _, _: &app_tab::CustomizeShortcuts, window, cx| {
            let editor = cx.new(|cx| shortcut_editor::ShortcutEditor::new(this.app.clone(), window, cx));
            this._subs_push(cx.subscribe(&editor, |this, _, _: &shortcut_editor::CloseShortcutEditor, cx| {
                this.shortcut_editor = None;
                cx.notify();
            }));
            this.shortcut_editor = Some(editor);
            cx.notify();
        })];
        Self { app: app.clone(), tab: Tab::General, scroll: ScrollHandle::new(), general, labels, inbox, accounts, filters, forwarding, appearance, app_tab, shortcut_editor: None, _subs: subs }
    }

    fn _subs_push(&mut self, s: Subscription) {
        self._subs.push(s);
    }

    fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.scroll.set_offset(point(px(0.0), px(0.0)));
            cx.notify();
        }
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let tabs = Tab::ALL.iter().map(|&tab| {
            let active = tab == self.tab;
            div()
                .id(SharedString::from(format!("settings-tab-{}", tab.label_key())))
                .flex_none()
                .px(u(12.0))
                .py(u(10.0))
                .mb(px(-1.0))
                .text_size(u(14.0))
                .whitespace_nowrap()
                .cursor_pointer()
                .border_b_2()
                .border_color(if active { p.accent } else { gpui_kit::transparent_black() })
                .text_color(if active { p.text1 } else { p.text2 })
                .hover(move |s| s.bg(p.hover))
                .child(t(tab.label_key()))
                .on_click(cx.listener(move |this, _, _, cx| this.select_tab(tab, cx)))
        });
        let content: AnyElement = match self.tab {
            Tab::General => self.general.clone().into_any_element(),
            Tab::Labels => div().pt(u(18.0)).child(self.labels.clone()).into_any_element(),
            Tab::Inbox => self.inbox.clone().into_any_element(),
            Tab::Accounts => self.accounts.clone().into_any_element(),
            Tab::Filters => self.filters.clone().into_any_element(),
            Tab::Forwarding => self.forwarding.clone().into_any_element(),
            Tab::Appearance => self.appearance.clone().into_any_element(),
            Tab::App => self.app_tab.clone().into_any_element(),
        };
        div()
            .relative()
            .size_full()
            .bg(p.surface)
            .text_color(p.text1)
            .child(
                div()
                    .id("settings-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px(u(40.0))
                    .py(u(28.0))
                    .child(div().mb(u(16.0)).text_size(u(22.0)).text_color(p.text1).child(t("settings.title")))
                    .child(div().flex().flex_row().flex_wrap().gap(u(4.0)).border_b_1().border_color(p.hairline_strong).mb(u(4.0)).children(tabs))
                    .child(
                        div()
                            .max_w(u(760.0))
                            .child(div().flex().flex_col().child(content))
                            .child(
                                div().pt(u(20.0)).flex().flex_row().child(
                                    primitives::outline_pill("settings-back", t("settings.backToInbox"), false, p)
                                        .px(u(24.0))
                                        .py(u(9.0))
                                        .text_size(u(14.0))
                                        .text_color(p.accent)
                                        .on_click(cx.listener(|this, _, _, cx| this.app.update(cx, |a, cx| a.select_view(View::Inbox, cx)))),
                                ),
                            ),
                    ),
            )
            .when_some(self.shortcut_editor.clone(), |d, editor| d.child(editor))
    }
}

/// Fills the settings slot and opens the screen on `MailAppEvent::OpenSettings`.
pub fn install(app: &Entity<MailApp>, window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| SettingsView::new(app, window, cx));
    app.update(cx, |a, cx| a.set_settings_slot(Some(view.into()), cx));
    cx.subscribe(app, |app, ev: &MailAppEvent, cx| {
        if matches!(ev, MailAppEvent::OpenSettings) {
            app.update(cx, |a, cx| a.select_view(View::Settings, cx));
        }
    })
    .detach();
}
