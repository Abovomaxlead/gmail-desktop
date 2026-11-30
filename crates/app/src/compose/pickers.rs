//! The composer's modal pickers: [`DrivePicker`] (insert a Drive file as a link), [`SlotPicker`]
//! ("propose times" from the calendar's open slots) and [`LayoutPicker`] (built-in and saved templates).
//! Ports of `DrivePicker.tsx`, `TimeSlotPicker.tsx`, `LayoutPicker.tsx`, `TemplatePreview.tsx` and the
//! `ComposeModal.tsx` shell. Each is its own view that emits a [`PickerEvent`]; the composer owns it,
//! shows it over the whole window and acts on the result. None of them touches the body.
//!
//! Read-only against Google: Drive and Calendar are only listed. Scope gaps (`SettingsOutcome::ScopeError`)
//! show the "reconnect this account" note, any other failure the "could not reach" note.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gn_core::scope::SettingsOutcome;
use gn_core::{ComposeTemplate, DriveFile, Interval, MailBackend};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::drive_files::{DriveGroup, group_by_modified, icon_url, is_folder};
use super::html_md::to_markdown;
use super::markdown::to_html;
use super::slots::{day_label, group_by_day, time_label};
use super::ui::{centered, modal_card, modal_header, primary_button, scrim, text_button};
use crate::html_render::parse_html;
use crate::html_render::render::image_from_bytes;
use crate::i18n::{self, t, t_args};
use crate::theme::{Palette, pal, u};
use crate::views::widgets::{CheckState, checkbox, loading_block};

/// What a picker tells its composer.
pub enum PickerEvent<T> {
    Dismiss,
    Done(T),
}

fn message(text: String, danger: bool, p: Palette) -> Div {
    div().px(u(4.0)).py(u(32.0)).flex().justify_center().text_size(u(14.0)).text_color(if danger { p.danger } else { p.text2 }).child(text)
}

// --- Drive -----------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Recent,
    MyDrive,
    SharedDrives,
    Shared,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Recent, Tab::MyDrive, Tab::SharedDrives, Tab::Shared];

    fn key(self) -> &'static str {
        match self {
            Tab::Recent => "drive.tab.recent",
            Tab::MyDrive => "drive.tab.myDrive",
            Tab::SharedDrives => "drive.tab.sharedDrives",
            Tab::Shared => "drive.tab.shared",
        }
    }
}

#[derive(Clone)]
struct Crumb {
    id: String,
    name: String,
    /// Set when the crumb is inside a shared drive; `None` for My Drive.
    drive_id: Option<String>,
}

/// What one load asks Drive for.
#[derive(Clone)]
enum Request {
    InDrive { drive_id: String, folder_id: String },
    Folder(String),
    Search(String),
    MyDrive,
    SharedDrives,
    Shared,
    Recent,
}

fn run_request(backend: &dyn MailBackend, account: i64, req: &Request) -> anyhow::Result<SettingsOutcome<Vec<DriveFile>>> {
    match req {
        Request::InDrive { drive_id, folder_id } => backend.drive_list_in_drive(account, drive_id, Some(folder_id)),
        Request::Folder(id) => backend.drive_list_folder(account, id),
        Request::Search(q) => backend.drive_search(account, q),
        Request::MyDrive => backend.drive_list_folder(account, "root"),
        Request::SharedDrives => backend.drive_list_shared_drive_folders(account),
        Request::Shared => backend.drive_list_shared_with_me(account),
        Request::Recent => backend.drive_list_recent(account),
    }
}

const SEARCH_DEBOUNCE_MS: u64 = 250;
const CARD_WIDTH: f32 = 150.0;

pub struct DrivePicker {
    backend: Arc<dyn MailBackend>,
    account_id: i64,
    search: Entity<InputState>,
    tab: Tab,
    crumbs: Vec<Crumb>,
    files: Vec<DriveFile>,
    loading: bool,
    scope_error: bool,
    /// Anything that is not a typed scope error: offline, a 5xx, or the 403 Google returns when the
    /// scopes were granted but the Drive API was never enabled on the Cloud project.
    load_failed: bool,
    /// Latest-wins guard: only the newest in-flight request may apply results.
    seq: u64,
    debounce: Option<Task<()>>,
    icons: HashMap<String, Option<Arc<Image>>>,
    focus: FocusHandle,
    _subs: Vec<Subscription>,
}

impl EventEmitter<PickerEvent<DriveFile>> for DrivePicker {}

impl DrivePicker {
    pub fn new(backend: Arc<dyn MailBackend>, account_id: i64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("drive.searchPlaceholder")));
        let handle = search.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        let sub = cx.subscribe(&search, |this: &mut Self, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                this.on_query_changed(cx);
            }
        });
        let mut picker = Self {
            backend,
            account_id,
            search,
            tab: Tab::Recent,
            crumbs: Vec::new(),
            files: Vec::new(),
            loading: true,
            scope_error: false,
            load_failed: false,
            seq: 0,
            debounce: None,
            icons: HashMap::new(),
            focus: cx.focus_handle(),
            _subs: vec![sub],
        };
        picker.reload(cx);
        picker
    }

    fn query(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_string()
    }

    fn request(&self, cx: &App) -> Request {
        let q = self.query(cx);
        // Once inside a folder the breadcrumb decides what to list, whatever tab we arrived from. At
        // the root, search wins: a search box in a file picker spans every drive the user can reach.
        if let Some(c) = self.crumbs.last() {
            return match &c.drive_id {
                Some(d) => Request::InDrive { drive_id: d.clone(), folder_id: c.id.clone() },
                None => Request::Folder(c.id.clone()),
            };
        }
        if !q.is_empty() {
            return Request::Search(q);
        }
        match self.tab {
            Tab::MyDrive => Request::MyDrive,
            Tab::SharedDrives => Request::SharedDrives,
            Tab::Shared => Request::Shared,
            Tab::Recent => Request::Recent,
        }
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.debounce = None;
        self.seq += 1;
        let seq = self.seq;
        self.loading = true;
        self.load_failed = false;
        let req = self.request(cx);
        let (backend, account) = (self.backend.clone(), self.account_id);
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { run_request(backend.as_ref(), account, &req) }).await;
            this.update(cx, |this, cx| {
                if this.seq != seq {
                    return;
                }
                this.loading = false;
                match result {
                    Ok(SettingsOutcome::Value(files)) => {
                        this.scope_error = false;
                        this.files = files;
                        this.fetch_icons(cx);
                    }
                    Ok(SettingsOutcome::ScopeError) => {
                        this.scope_error = true;
                        this.files.clear();
                    }
                    Ok(SettingsOutcome::Unavailable) => {
                        this.scope_error = false;
                        this.files.clear();
                    }
                    Err(e) => {
                        log::warn!("[drive-picker] load failed: {e:#}");
                        this.load_failed = true;
                        this.scope_error = false;
                        this.files.clear();
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Only typing is debounced: opening a folder or switching tabs is a direct action.
    fn on_query_changed(&mut self, cx: &mut Context<Self>) {
        if self.query(cx).is_empty() {
            self.reload(cx);
            return;
        }
        self.seq += 1;
        self.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(SEARCH_DEBOUNCE_MS)).await;
            this.update(cx, |this, cx| this.reload(cx)).ok();
        }));
    }

    fn open_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = tab;
        self.crumbs.clear();
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.reload(cx);
    }

    /// Entering a folder drops the search, otherwise the query would keep overriding the folder.
    fn open_folder(&mut self, file: &DriveFile, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.crumbs.push(Crumb { id: file.id.clone(), name: file.name.clone(), drive_id: file.drive_id.clone() });
        self.reload(cx);
    }

    fn fetch_icons(&mut self, cx: &mut Context<Self>) {
        let urls: Vec<String> = self.files.iter().filter_map(|f| icon_url(&f.icon_link, 64)).filter(|u| !self.icons.contains_key(u)).collect();
        for url in urls {
            self.icons.insert(url.clone(), None);
            let backend = self.backend.clone();
            let key = url.clone();
            cx.spawn(async move |this, cx| {
                let image = cx.background_spawn(async move { backend.fetch_remote_image(&url) }).await;
                let image = image.ok().and_then(|a| image_from_bytes(a.bytes));
                this.update(cx, |this, cx| {
                    this.icons.insert(key, image);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    fn card(&self, file: &DriveFile, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let folder = is_folder(file);
        let picked = file.clone();
        let icon = icon_url(&file.icon_link, 64).and_then(|u| self.icons.get(&u).cloned().flatten());
        div()
            .id(SharedString::from(format!("drive-{}", file.id)))
            .w(u(CARD_WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(u(8.0))
            .border_1()
            .border_color(p.hairline_strong)
            .cursor_pointer()
            .hover(move |s| s.border_color(p.accent).bg(p.hover))
            .tooltip(crate::views::widgets::tooltip(file.name.clone()))
            .child(
                div()
                    .h(u(104.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(p.hover)
                    .child(match icon.clone() {
                        Some(i) => img(ImageSource::Image(i)).size(u(40.0)).into_any_element(),
                        None => div().text_size(u(24.0)).text_color(p.text3).child("□").into_any_element(),
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(8.0))
                    .px(u(8.0))
                    .py(u(8.0))
                    .border_t_1()
                    .border_color(p.hairline)
                    .when_some(icon, |d, i| d.child(img(ImageSource::Image(i)).size(u(16.0)).flex_none()))
                    .child(div().min_w_0().text_size(u(12.0)).truncate().child(file.name.clone())),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if folder {
                    this.open_folder(&picked, window, cx);
                } else {
                    cx.emit(PickerEvent::Done(picked.clone()));
                }
            }))
    }

    fn grid(&self, files: &[DriveFile], p: Palette, cx: &mut Context<Self>) -> Div {
        div().flex().flex_row().flex_wrap().gap(u(12.0)).children(files.iter().map(|f| self.card(f, p, cx).into_any_element()))
    }
}

impl Render for DrivePicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let searching = !self.query(cx).is_empty();
        let in_folder = !self.crumbs.is_empty();
        // Recent and search results are time-ordered, so date headings help; a folder listing is
        // name-ordered and grouping it by date would scatter it.
        let browsing = in_folder || (matches!(self.tab, Tab::MyDrive | Tab::SharedDrives) && !searching);

        let tabs = div().flex().flex_row().gap(u(4.0)).mb(u(12.0)).border_b_1().border_color(p.hairline).children(Tab::ALL.map(|tab| {
            let active = tab == self.tab;
            div()
                .id(SharedString::from(format!("drive-tab-{tab:?}")))
                .px(u(12.0))
                .pb(u(8.0))
                .text_size(u(14.0))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .border_b_2()
                .border_color(if active { p.accent } else { gpui_kit::transparent_black() })
                .text_color(if active { p.accent } else { p.text2 })
                .child(t(tab.key()))
                .on_click(cx.listener(move |this, _, window, cx| this.open_tab(tab, window, cx)))
        }));

        let crumbs = in_folder.then(|| {
            let root = div()
                .id("drive-crumb-root")
                .px(u(4.0))
                .py(u(2.0))
                .rounded(u(4.0))
                .cursor_pointer()
                .hover(move |s| s.bg(p.hover))
                .child(t(self.tab.key()))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.crumbs.clear();
                    this.reload(cx);
                }));
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(u(4.0))
                .mb(u(8.0))
                .text_size(u(12.0))
                .text_color(p.text2)
                .child(root)
                .children(self.crumbs.iter().enumerate().map(|(i, c)| {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(u(4.0))
                        .child("›")
                        .child(
                            div()
                                .id(SharedString::from(format!("drive-crumb-{i}")))
                                .max_w(u(160.0))
                                .truncate()
                                .px(u(4.0))
                                .py(u(2.0))
                                .rounded(u(4.0))
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover))
                                .child(c.name.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.crumbs.truncate(i + 1);
                                    this.reload(cx);
                                })),
                        )
                }))
        });

        let body: AnyElement = if self.scope_error {
            message(t("drive.reconnectNeeded"), false, p).into_any_element()
        } else if self.load_failed {
            message(t("drive.loadFailed"), true, p).into_any_element()
        } else if self.loading {
            loading_block("drive-loading", t("drive.loading"), p).py(u(32.0)).into_any_element()
        } else if self.files.is_empty() {
            let text = if in_folder {
                t("drive.emptyFolder")
            } else if self.tab == Tab::SharedDrives && !searching {
                t("drive.noDrives")
            } else {
                t("drive.noResults")
            };
            message(text, false, p).into_any_element()
        } else if browsing {
            self.grid(&self.files.clone(), p, cx).into_any_element()
        } else {
            let groups: Vec<DriveGroup> = group_by_modified(&self.files, chrono::Local::now().timestamp_millis());
            div()
                .flex()
                .flex_col()
                .gap(u(16.0))
                .children(groups.into_iter().map(|g| {
                    div()
                        .child(div().mb(u(8.0)).text_size(u(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.text2).child(t(g.key.label_key())))
                        .child(self.grid(&g.files, p, cx))
                        .into_any_element()
                }))
                .into_any_element()
        };

        let (header, close) = modal_header(t("drive.title"), t("composer.close"), p);
        scrim("drive-scrim", true)
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(PickerEvent::Dismiss)))
            .child(centered(
                modal_card(p, 680.0)
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(|_, ev: &KeyDownEvent, _, cx| {
                        if ev.keystroke.key == "escape" {
                            cx.emit(PickerEvent::Dismiss);
                            cx.stop_propagation();
                        }
                    }))
                    .child(header.child(close.on_click(cx.listener(|_, _, _, cx| cx.emit(PickerEvent::Dismiss)))))
                    .child(
                        div()
                            .id("drive-body")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(u(16.0))
                            .py(u(12.0))
                            .child(div().mb(u(12.0)).child(Input::new(&self.search)))
                            .child(tabs)
                            .children(crumbs)
                            .child(body),
                    ),
            ))
    }
}

// --- propose times ---------------------------------------------------------------------------------

pub struct SlotPicker {
    slots: Vec<Interval>,
    selected: Vec<Interval>,
    loading: bool,
    scope_error: bool,
    load_failed: bool,
    focus: FocusHandle,
}

impl EventEmitter<PickerEvent<Vec<Interval>>> for SlotPicker {}

impl SlotPicker {
    pub fn new(backend: Arc<dyn MailBackend>, account_id: i64, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { backend.calendar_open_slots(account_id) }).await;
            this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok(SettingsOutcome::Value(slots)) => this.slots = slots,
                    Ok(SettingsOutcome::ScopeError) => this.scope_error = true,
                    Ok(SettingsOutcome::Unavailable) => {}
                    Err(e) => {
                        log::warn!("[slot-picker] load failed: {e:#}");
                        this.load_failed = true;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self { slots: Vec::new(), selected: Vec::new(), loading: true, scope_error: false, load_failed: false, focus: cx.focus_handle() }
    }

    fn toggle(&mut self, slot: Interval, cx: &mut Context<Self>) {
        match self.selected.iter().position(|s| *s == slot) {
            Some(i) => {
                self.selected.remove(i);
            }
            None => self.selected.push(slot),
        }
        cx.notify();
    }
}

impl Render for SlotPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let lang = i18n::language();
        if !self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
        }
        let body: AnyElement = if self.scope_error {
            message(t("slots.reconnectNeeded"), false, p).into_any_element()
        } else if self.load_failed {
            message(t("slots.loadFailed"), true, p).into_any_element()
        } else if self.loading {
            loading_block("slots-loading", t("slots.loading"), p).py(u(24.0)).into_any_element()
        } else if self.slots.is_empty() {
            message(t("slots.none"), false, p).into_any_element()
        } else {
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(u(16.0))
                .children(group_by_day(&self.slots).into_iter().map(|(key, slots)| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(u(4.0))
                        .w(u(150.0))
                        .child(
                            div()
                                .px(u(4.0))
                                .pb(u(4.0))
                                .border_b_1()
                                .border_color(p.hairline)
                                .text_size(u(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text2)
                                .child(day_label(slots[0].start, lang)),
                        )
                        .children(slots.into_iter().map(|slot| {
                            let on = self.selected.contains(&slot);
                            div()
                                .id(SharedString::from(format!("slot-{key}-{}", slot.start)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(u(8.0))
                                .px(u(4.0))
                                .py(u(4.0))
                                .rounded(u(4.0))
                                .text_size(u(14.0))
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover))
                                .child(checkbox(if on { CheckState::Checked } else { CheckState::Unchecked }, p))
                                .child(format!("{}–{}", time_label(slot.start), time_label(slot.end)))
                                .on_click(cx.listener(move |this, _, _, cx| this.toggle(slot, cx)))
                        }))
                }))
                .into_any_element()
        };
        let count = self.selected.len().to_string();
        let can_insert = !self.selected.is_empty();
        let (header, close) = modal_header(t("slots.title"), t("composer.close"), p);
        scrim("slots-scrim", true)
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(PickerEvent::Dismiss)))
            .child(centered(
                modal_card(p, 640.0)
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(|_, ev: &KeyDownEvent, _, cx| {
                        if ev.keystroke.key == "escape" {
                            cx.emit(PickerEvent::Dismiss);
                            cx.stop_propagation();
                        }
                    }))
                    .child(header.child(close.on_click(cx.listener(|_, _, _, cx| cx.emit(PickerEvent::Dismiss)))))
                    .child(div().id("slots-body").flex_1().min_h_0().overflow_y_scroll().px(u(16.0)).py(u(12.0)).child(body))
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .px(u(16.0))
                            .py(u(12.0))
                            .border_t_1()
                            .border_color(p.hairline)
                            .child(div().text_size(u(14.0)).text_color(p.text2).child(t_args("slots.selected", &[("count", &count)])))
                            .child(primary_button("slots-insert", t("slots.insert"), can_insert, p).on_click(cx.listener(|this, _, _, cx| {
                                if !this.selected.is_empty() {
                                    cx.emit(PickerEvent::Done(this.selected.clone()));
                                }
                            }))),
                    ),
            ))
    }
}

// --- layouts ---------------------------------------------------------------------------------------

/// A built-in layout: the Markdown it starts a message with.
pub struct BuiltinLayout {
    pub id: &'static str,
    pub name: String,
    pub markdown: String,
}

/// The five built-in layouts, localised through `tr` (a translator in the shape of `gn_core::Translate`).
/// Where the Electron templates were inline-styled HTML, these are Markdown: headings, a greeting and a
/// sign-off, with room to type in between.
pub fn builtin_layouts(tr: &dyn Fn(&str) -> String) -> Vec<BuiltinLayout> {
    let mk = |id: &'static str, name_key: &str, markdown: String| BuiltinLayout { id, name: tr(name_key), markdown };
    vec![
        mk("business", "layout.business", format!("{}\n\n\n\n{}", tr("layout.business.greeting"), tr("layout.business.signoff"))),
        mk("announcement", "layout.announcement", format!("# {}\n\n\n", tr("layout.announcement.heading"))),
        mk(
            "newsletter",
            "layout.newsletter",
            format!("# {}\n\n## {}\n\n\n## {}\n\n", tr("layout.newsletter.heading"), tr("layout.newsletter.section"), tr("layout.newsletter.section")),
        ),
        mk("invitation", "layout.invitation", format!("## {}\n\n{}\n\n", tr("layout.invitation.heading"), tr("layout.invitation.details"))),
        mk("thanks", "layout.thanks", format!("{}\n\n{}\n\n", tr("layout.thanks.greeting"), tr("layout.thanks.body"))),
    ]
}

/// The first lines of a layout's text, for its preview card.
pub fn preview_lines(markdown: &str) -> Vec<String> {
    parse_html(&to_html(markdown)).plain_text().lines().map(str::trim).filter(|l| !l.is_empty()).take(7).map(str::to_string).collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LayoutTab {
    Builtin,
    Saved,
}

pub struct LayoutPicker {
    backend: Arc<dyn MailBackend>,
    /// The current body as HTML, stored when the user saves it as a template.
    current_html: String,
    tab: LayoutTab,
    templates: Vec<ComposeTemplate>,
    renaming: Option<i64>,
    rename_input: Entity<InputState>,
    saving: bool,
    save_input: Entity<InputState>,
    focus: FocusHandle,
    _subs: Vec<Subscription>,
}

impl EventEmitter<PickerEvent<String>> for LayoutPicker {}

impl LayoutPicker {
    pub fn new(backend: Arc<dyn MailBackend>, current_html: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Templates load each time the picker opens, so one saved elsewhere shows up.
        let b = backend.clone();
        cx.spawn(async move |this, cx| {
            let rows = cx.background_spawn(async move { b.list_templates() }).await;
            this.update(cx, |this, cx| {
                if let Ok(rows) = rows {
                    this.templates = rows;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        let rename_input = cx.new(|cx| InputState::new(window, cx));
        let save_input = cx.new(|cx| InputState::new(window, cx).placeholder(t("layout.templateName")));
        let subs = vec![
            cx.subscribe(&rename_input, |this: &mut Self, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.submit_rename(cx);
                }
            }),
            cx.subscribe(&save_input, |this: &mut Self, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.submit_save(cx);
                }
            }),
        ];
        Self {
            backend,
            current_html,
            tab: LayoutTab::Builtin,
            templates: Vec::new(),
            renaming: None,
            rename_input,
            saving: false,
            save_input,
            focus: cx.focus_handle(),
            _subs: subs,
        }
    }

    fn submit_rename(&mut self, cx: &mut Context<Self>) {
        let name = self.rename_input.read(cx).value().trim().to_string();
        if let Some(id) = self.renaming.take()
            && !name.is_empty()
        {
            if let Some(tpl) = self.templates.iter_mut().find(|t| t.id == id) {
                tpl.name = name.clone();
            }
            let backend = self.backend.clone();
            cx.background_spawn(async move {
                if let Err(e) = backend.rename_template(id, &name) {
                    log::warn!("rename template failed: {e:#}");
                }
            })
            .detach();
        }
        cx.notify();
    }

    fn submit_save(&mut self, cx: &mut Context<Self>) {
        let name = self.save_input.read(cx).value().trim().to_string();
        self.saving = false;
        if name.is_empty() {
            cx.notify();
            return;
        }
        let (backend, html) = (self.backend.clone(), self.current_html.clone());
        cx.spawn(async move |this, cx| {
            let row = cx.background_spawn(async move { backend.create_template(&name, &html) }).await;
            this.update(cx, |this, cx| {
                match row {
                    Ok(row) => this.templates.insert(0, row),
                    Err(e) => log::warn!("save template failed: {e:#}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn delete(&mut self, id: i64, cx: &mut Context<Self>) {
        self.templates.retain(|t| t.id != id);
        let backend = self.backend.clone();
        cx.background_spawn(async move {
            if let Err(e) = backend.delete_template(id) {
                log::warn!("delete template failed: {e:#}");
            }
        })
        .detach();
        cx.notify();
    }

    fn preview_card(lines: Vec<String>, p: Palette) -> Div {
        div()
            .w(u(168.0))
            .h(u(200.0))
            .flex_none()
            .overflow_hidden()
            .rounded(u(4.0))
            .border_1()
            .border_color(p.hairline_strong)
            .bg(rgb(0xffffff))
            .p(u(10.0))
            .flex()
            .flex_col()
            .gap(u(4.0))
            .text_size(u(10.0))
            .text_color(rgb(0x202124))
            .children(lines.into_iter().map(|l| div().truncate().child(l)))
    }

    fn card_frame(id: SharedString, p: Palette) -> Stateful<Div> {
        div()
            .id(id)
            .flex()
            .flex_col()
            .items_center()
            .gap(u(8.0))
            .p(u(8.0))
            .rounded(u(8.0))
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .cursor_pointer()
            .hover(move |s| s.border_color(p.accent).bg(p.hover))
    }
}

impl Render for LayoutPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let tab_button = |id: &'static str, label: String, active: bool| {
            div()
                .id(id)
                .flex_1()
                .flex()
                .justify_center()
                .px(u(12.0))
                .py(u(6.0))
                .rounded(u(4.0))
                .text_size(u(14.0))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .when(active, |d| d.bg(p.surface).text_color(p.text1).shadow_sm())
                .when(!active, |d| d.text_color(p.text2))
                .child(label)
        };
        let tabs = div()
            .flex()
            .flex_row()
            .gap(u(4.0))
            .mb(u(12.0))
            .p(u(4.0))
            .rounded(u(4.0))
            .bg(p.hover)
            .child(tab_button("layout-tab-builtin", t("layout.builtinTab"), self.tab == LayoutTab::Builtin).on_click(cx.listener(|this, _, _, cx| {
                this.tab = LayoutTab::Builtin;
                cx.notify();
            })))
            .child(tab_button("layout-tab-saved", t("layout.savedTab"), self.tab == LayoutTab::Saved).on_click(cx.listener(|this, _, _, cx| {
                this.tab = LayoutTab::Saved;
                cx.notify();
            })));

        let body: AnyElement = match self.tab {
            LayoutTab::Builtin => div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(u(12.0))
                .children(builtin_layouts(&t).into_iter().map(|l| {
                    let md = l.markdown.clone();
                    Self::card_frame(SharedString::from(format!("layout-{}", l.id)), p)
                        .child(Self::preview_card(preview_lines(&l.markdown), p))
                        .child(div().text_size(u(14.0)).font_weight(FontWeight::MEDIUM).child(l.name))
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(PickerEvent::Done(md.clone()))))
                }))
                .into_any_element(),
            LayoutTab::Saved => {
                let templates = self.templates.clone();
                let grid: AnyElement = if templates.is_empty() {
                    message(t("layout.noSaved"), false, p).py(u(24.0)).into_any_element()
                } else {
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(u(12.0))
                        .children(templates.into_iter().map(|tpl| {
                            let md = to_markdown(&tpl.html);
                            let apply_md = md.clone();
                            let id = tpl.id;
                            let name = tpl.name.clone();
                            let renaming = self.renaming == Some(id);
                            let title = if renaming {
                                div().w_full().child(Input::new(&self.rename_input)).into_any_element()
                            } else {
                                div().w_full().text_size(u(14.0)).truncate().flex().justify_center().child(tpl.name.clone()).into_any_element()
                            };
                            let rename_name = tpl.name.clone();
                            Self::card_frame(SharedString::from(format!("tpl-{id}")), p)
                                .child(Self::preview_card(preview_lines(&md), p))
                                .child(title)
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .gap(u(4.0))
                                        .child(
                                            text_button(SharedString::from(format!("tpl-rename-{id}")), t("layout.rename"), p.text2, p).on_click(cx.listener(
                                                move |this, _, window, cx| {
                                                    cx.stop_propagation();
                                                    this.renaming = Some(id);
                                                    let n = rename_name.clone();
                                                    this.rename_input.update(cx, |s, cx| s.set_value(n, window, cx));
                                                    let h = this.rename_input.read(cx).focus_handle(cx);
                                                    window.focus(&h, cx);
                                                    cx.notify();
                                                },
                                            )),
                                        )
                                        .child(
                                            text_button(SharedString::from(format!("tpl-delete-{id}")), t("layout.delete"), p.danger, p).on_click(cx.listener(
                                                move |_, _, window, cx| {
                                                    cx.stop_propagation();
                                                    // Deleting a user-authored layout is unrecoverable: confirm first.
                                                    let msg = t_args("layout.deleteConfirm", &[("name", &name)]);
                                                    let (yes, no) = (t("layout.delete"), t("common.cancel"));
                                                    let answer = window.prompt(PromptLevel::Warning, &msg, None, &[yes.as_str(), no.as_str()], cx);
                                                    cx.spawn(async move |this, cx| {
                                                        if answer.await == Ok(0) {
                                                            this.update(cx, |this, cx| this.delete(id, cx)).ok();
                                                        }
                                                    })
                                                    .detach();
                                                },
                                            )),
                                        ),
                                )
                                .on_click(cx.listener(move |_, _, _, cx| cx.emit(PickerEvent::Done(apply_md.clone()))))
                        }))
                        .into_any_element()
                };
                let save: AnyElement = if self.saving {
                    let ok = !self.save_input.read(cx).value().trim().is_empty();
                    div()
                        .flex()
                        .flex_row()
                        .gap(u(8.0))
                        .items_center()
                        .child(div().flex_1().child(Input::new(&self.save_input)))
                        .child(primary_button("layout-save-ok", t("layout.saveCurrent"), ok, p).on_click(cx.listener(|this, _, _, cx| this.submit_save(cx))))
                        .into_any_element()
                } else {
                    text_button("layout-save", t("layout.saveCurrent"), p.accent, p)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.saving = true;
                            this.save_input.update(cx, |s, cx| s.set_value("", window, cx));
                            let h = this.save_input.read(cx).focus_handle(cx);
                            window.focus(&h, cx);
                            cx.notify();
                        }))
                        .into_any_element()
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(u(12.0))
                    .child(grid)
                    .child(div().pt(u(12.0)).border_t_1().border_color(p.hairline_strong).child(save))
                    .into_any_element()
            }
        };

        if !self.focus.contains_focused(window, cx) && !self.saving && self.renaming.is_none() {
            window.focus(&self.focus, cx);
        }
        let (header, close) = modal_header(t("layout.title"), t("composer.close"), p);
        scrim("layout-scrim", true)
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(PickerEvent::Dismiss)))
            .child(centered(
                modal_card(p, 640.0)
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                        if ev.keystroke.key == "escape" {
                            // Cancel the rename/save only; a second Escape closes the picker.
                            if this.renaming.take().is_some() || std::mem::take(&mut this.saving) {
                                cx.notify();
                            } else {
                                cx.emit(PickerEvent::Dismiss);
                            }
                            cx.stop_propagation();
                        }
                    }))
                    .child(header.child(close.on_click(cx.listener(|_, _, _, cx| cx.emit(PickerEvent::Dismiss)))))
                    .child(div().id("layout-body").flex_1().min_h_0().overflow_y_scroll().px(u(16.0)).py(u(12.0)).child(tabs).child(body)),
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::{builtin_layouts, preview_lines, to_html};

    fn tr(key: &str) -> String {
        match key {
            "layout.business.greeting" => "Dear,".into(),
            "layout.business.signoff" => "Kind regards,".into(),
            other => other.to_string(),
        }
    }

    #[test]
    fn five_builtin_layouts_in_order() {
        let ids: Vec<&str> = builtin_layouts(&tr).iter().map(|l| l.id).collect();
        assert_eq!(ids, ["business", "announcement", "newsletter", "invitation", "thanks"]);
    }

    #[test]
    fn business_layout_leaves_room_between_greeting_and_signoff() {
        let layouts = builtin_layouts(&tr);
        assert_eq!(layouts[0].markdown, "Dear,\n\n\n\nKind regards,");
        assert_eq!(preview_lines(&layouts[0].markdown), vec!["Dear,", "Kind regards,"]);
    }

    #[test]
    fn headings_survive_into_html() {
        let layouts = builtin_layouts(&tr);
        assert!(to_html(&layouts[2].markdown).contains("<h1>"));
        assert!(to_html(&layouts[2].markdown).contains("<h2>"));
    }
}
