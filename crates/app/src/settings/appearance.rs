//! The Appearance tab ("Weergave"): every look-and-layout choice — UI scale, theme, accent, list
//! density, reading pane, list/sidebar/reader width, attachment placement, sidebar density, inbox type
//! and which system folders the sidebar shows. Each layout choice carries a small schematic preview.
//! Changes go through `MailApp::update_settings`, so they apply live.

use gn_core::settings::{AccentName, AttachmentsPosition, Density, InboxType, PaneLayout, PanelWidth, ReaderWidth, UiScale};
use gn_core::theme::ThemeSetting;
use gpui_kit::*;

use super::layout_controls::*;
use super::primitives::*;
use super::server::{current_settings, setting};
use crate::app::MailApp;
use crate::i18n::t;
use crate::logic::SYSTEM_VIEWS;
use crate::theme::{pal, u};

pub struct AppearancePanel {
    app: Entity<MailApp>,
    select: SelectState,
    _observe: Subscription,
}

impl AppearancePanel {
    pub fn new(app: Entity<MailApp>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&app, |_, _, cx| cx.notify());
        Self { app, select: SelectState::default(), _observe }
    }
}

impl SelectHost for AppearancePanel {
    fn select_state(&mut self) -> &mut SelectState {
        &mut self.select
    }
}

fn accent_key(a: AccentName) -> &'static str {
    match a {
        AccentName::Blue => "accent.blue",
        AccentName::Red => "accent.red",
        AccentName::Green => "accent.green",
        AccentName::Purple => "accent.purple",
    }
}

fn width_key(w: PanelWidth) -> &'static str {
    match w {
        PanelWidth::Narrow => "width.narrow",
        PanelWidth::Normal => "width.normal",
        PanelWidth::Wide => "width.wide",
    }
}

impl Render for AppearancePanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.select.begin_frame();
        let p = pal(cx);
        let s = current_settings(&self.app, cx);
        let app = self.app.clone();
        type C = Choice<AppearancePanel>;

        let ui_scale = segmented(
            "ui-scale",
            UiScale::ALL.iter().map(|&v| C::new(format!("{}%", v.value()), s.ui_scale == v, setting(&app, move |s| s.ui_scale = v))).collect(),
            p,
            cx,
        );

        let themes = [(ThemeSetting::System, "appearance.theme.system"), (ThemeSetting::Light, "appearance.theme.light"), (ThemeSetting::Dark, "appearance.theme.dark")];
        let current_theme = themes.iter().find(|(v, _)| *v == s.theme).map(|(_, k)| t(k)).unwrap_or_default();
        let theme_select = select(
            "theme-select",
            self.select.is_open("theme-select"),
            current_theme,
            themes.iter().map(|&(v, k)| C::new(t(k), s.theme == v, setting(&app, move |s| s.theme = v))).collect(),
            true,
            p,
            cx,
        );

        let accents = div().flex().flex_row().gap(u(12.0)).flex_none().children(AccentName::ALL.iter().enumerate().map(|(i, &a)| {
            let active = s.accent == a;
            let set = setting::<Self>(&app, move |s| s.accent = a);
            div()
                .id(SharedString::from(format!("accent-{i}")))
                .size(u(30.0))
                .rounded_full()
                .cursor_pointer()
                .border_2()
                .border_color(if active { p.text1 } else { gpui_kit::transparent_black() })
                .p(u(2.0))
                .tooltip(crate::views::widgets::tooltip(t(accent_key(a))))
                .child(div().size_full().rounded_full().bg(rgb(a.rgb())))
                .on_click(cx.listener(move |this, _, window, cx| set(this, window, cx)))
        }));

        let density_choices = |current: Density, set: fn(&mut gn_core::settings::Settings, Density)| -> Vec<C> {
            [(Density::Comfortable, "appearance.density.comfortable"), (Density::Compact, "appearance.density.compact")]
                .iter()
                .map(|&(v, k)| C::new(t(k), current == v, setting(&app, move |s| set(s, v))).with_preview(density_preview(v, p)))
                .collect()
        };
        let density = preview_radio_group("density", density_choices(s.density, |s, v| s.density = v), p, cx);
        let sidebar_density = preview_radio_group("sidebar-density", density_choices(s.sidebar_density, |s, v| s.sidebar_density = v), p, cx);

        let pane = preview_radio_group(
            "pane-layout",
            [(PaneLayout::Right, "inbox.pane.right"), (PaneLayout::Bottom, "inbox.pane.bottom"), (PaneLayout::Off, "inbox.pane.off")]
                .iter()
                .map(|&(v, k)| C::new(t(k), s.pane_layout == v, setting(&app, move |s| s.pane_layout = v)).with_preview(pane_preview(v, p)))
                .collect(),
            p,
            cx,
        );

        let widths = [PanelWidth::Narrow, PanelWidth::Normal, PanelWidth::Wide];
        let list_width = preview_radio_group(
            "list-width",
            widths.iter().map(|&w| C::new(t(width_key(w)), s.list_width == w, setting(&app, move |s| s.list_width = w)).with_preview(list_width_preview(w, p))).collect(),
            p,
            cx,
        );
        let sidebar_width = preview_radio_group(
            "sidebar-width",
            widths
                .iter()
                .map(|&w| C::new(t(width_key(w)), s.sidebar_width == w, setting(&app, move |s| s.sidebar_width = w)).with_preview(sidebar_width_preview(w, p)))
                .collect(),
            p,
            cx,
        );
        let reader_width = preview_radio_group(
            "reader-width",
            [(ReaderWidth::Comfortable, "inbox.readerWidth.comfortable"), (ReaderWidth::Full, "inbox.readerWidth.full")]
                .iter()
                .map(|&(v, k)| C::new(t(k), s.reader_width == v, setting(&app, move |s| s.reader_width = v)).with_preview(reader_width_preview(v, p)))
                .collect(),
            p,
            cx,
        );
        let attachments = preview_radio_group(
            "attachments-position",
            [(AttachmentsPosition::Top, "inbox.attachmentsPosition.top"), (AttachmentsPosition::Bottom, "inbox.attachmentsPosition.bottom")]
                .iter()
                .map(|&(v, k)| C::new(t(k), s.attachments_position == v, setting(&app, move |s| s.attachments_position = v)).with_preview(attachments_preview(v, p)))
                .collect(),
            p,
            cx,
        );
        let inbox_type = preview_radio_group(
            "inbox-type",
            [
                (InboxType::Default, "inboxType.default"),
                (InboxType::Unread, "inboxType.unread"),
                (InboxType::Starred, "inboxType.starred"),
                (InboxType::Important, "inboxType.important"),
            ]
            .iter()
            .map(|&(v, k)| C::new(t(k), s.inbox_type == v, setting(&app, move |s| s.inbox_type = v)).with_preview(inbox_type_preview(v, p)))
            .collect(),
            p,
            cx,
        );

        let folders = div().rounded(u(10.0)).border_1().border_color(p.hairline).p(u(6.0)).child(
            div().grid().grid_cols(2).gap_x(u(8.0)).gap_y(u(2.0)).children(SYSTEM_VIEWS.iter().map(|sv| {
                let visible = !s.hidden_system_views.iter().any(|k| k == sv.key);
                let key = sv.key;
                let toggle_it = setting::<Self>(&app, move |s| {
                    if let Some(i) = s.hidden_system_views.iter().position(|k| k == key) {
                        s.hidden_system_views.remove(i);
                    } else {
                        s.hidden_system_views.push(key.to_string());
                    }
                });
                check_row(SharedString::from(format!("folder-{key}")), t(sv.title_key), visible, toggle_it, p, cx).px(u(10.0)).py(u(8.0)).rounded(u(8.0)).hover(move |st| st.bg(p.hover)).text_color(if visible { p.text1 } else { p.text3 })
            })),
        );

        div()
            .flex()
            .flex_col()
            .child(heading(t("appearance.section.interface"), p))
            .child(row(t("appearance.uiScale.title"), t("appearance.uiScale.desc"), ui_scale, false, p))
            .child(row(t("appearance.theme.title"), t("appearance.theme.desc"), theme_select, false, p))
            .child(row(t("appearance.accent.title"), t("appearance.accent.desc"), accents, false, p))
            .child(heading(t("appearance.section.layout"), p))
            .child(row(t("appearance.density.title"), t("appearance.density.desc"), density, false, p))
            .child(row(t("inbox.readingPane.title"), t("inbox.readingPane.desc"), pane, false, p))
            .child(row(t("inbox.listWidth.title"), t("inbox.listWidth.desc"), list_width, false, p))
            .child(row(t("inbox.sidebarWidth.title"), t("inbox.sidebarWidth.desc"), sidebar_width, false, p))
            .child(row(t("inbox.readerWidth.title"), t("inbox.readerWidth.desc"), reader_width, false, p))
            .child(row(t("inbox.attachmentsPosition.title"), t("inbox.attachmentsPosition.desc"), attachments, false, p))
            .child(row(t("inbox.sidebarDensity.title"), t("inbox.sidebarDensity.desc"), sidebar_density, false, p))
            .child(heading(t("appearance.section.inbox"), p))
            .child(row(t("inboxType.title"), t("inboxType.desc"), inbox_type, false, p))
            .child(heading(t("appearance.section.folders"), p))
            .child(row(t("inbox.systemFolders.title"), t("inbox.systemFolders.desc"), folders, true, p))
    }
}
