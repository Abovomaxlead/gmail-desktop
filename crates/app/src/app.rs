//! The root view `MailApp`: owns the whole shell state (accounts, active account, current view, thread
//! page, selection, open thread, settings, loading flags, toast) and talks to the backend.
//!
//! Every backend call is blocking, so it runs on `cx.background_spawn` and updates this entity when it
//! completes ([`MailApp::run_bg`]). Pushed `BackendEvent`s are drained by a background task and turned
//! into scoped reloads. Rendering lives in `views/`, the optimistic thread mutations in `actions.rs`.
//!
//! # Extension points (for the search bar, composer, settings, menus, shortcuts and web panes)
//!
//! *Events* (`cx.subscribe(&app, ..)`, see [`MailAppEvent`]): `Compose` (reply/forward/new/draft/mailto
//! seed to open a composer for an account), `OpenSettings`, `ThreadContextMenu`, `LabelContextMenu`,
//! `ManageLabels`, `SnoozeRequested`, `PaneChanged`, `ViewChanged`, `AccountChanged`, `Backend` (every
//! raw backend event, e.g. `StoreChanged{Outbox|Transfers|Settings}`).
//!
//! *Slots*: [`MailApp::set_search_slot`] (header search bar), [`MailApp::set_settings_slot`] (shown when
//! the view is `View::Settings`), [`MailApp::set_pane_slot`] (Chat/Meet/Calendar web panes) and
//! [`MailApp::set_inline_composer`] (rendered under the last message of the open thread).
//!
//! *Commands* (all `pub`, usable from key bindings and menus): `select_view`, `show_search_results`,
//! `clear_search`, `open_thread`, `close_thread`, `select_next_thread`/`select_prev_thread`,
//! `archive_thread`, `trash_thread`, `report_spam`, `mute_thread`, `toggle_read`, `toggle_star`,
//! `set_important`, `set_thread_labels`, `move_thread`, `snooze_thread`, `unsnooze_thread`,
//! `bulk_action`, `reply`, `reply_thread`, `forward`, `forward_thread`, `compose_new`, `refresh`,
//! `reload`, `set_pane`, `toggle_sidebar`, `update_settings`, `toast`, `toast_with_undo`, `run_undo`.
//!
//! *Queries*: `backend`, `settings`, `accounts`, `active_account`, `view`, `threads`, `labels`,
//! `selected_thread_ids`, `open_thread_id`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use gn_core::settings::{InboxType, Settings};
use gn_core::view::View;
use gn_core::{
    AccountRow, AttachmentMeta, BackendEvent, ComposeSeed, DraftRow, LabelRow, MailBackend, MessageRow, Pane, SnoozedThread, StoreScope, ThreadPage, ThreadRow, ViewCounts,
    clamp_page,
};
use gpui_kit::*;

use crate::i18n::{self, t, t_args};
use crate::logic::{ListRow, Selection, build_rows};
use crate::reader::ReaderView;
use crate::theme;

/// Something the shell tells the rest of the app about. Other agents subscribe with `cx.subscribe`.
#[derive(Debug, Clone)]
pub enum MailAppEvent {
    /// Open a composer for `account_id` seeded with `seed` (new mail, reply, forward, draft, `mailto:`).
    Compose { account_id: i64, seed: ComposeSeed },
    /// The settings gear was clicked.
    OpenSettings,
    /// Right-click on a thread row at window position `position`.
    ThreadContextMenu { account_id: i64, thread: ThreadRow, position: Point<Pixels> },
    /// Right-click on a sidebar label row.
    LabelContextMenu { account_id: i64, label: LabelRow, position: Point<Pixels> },
    /// The sidebar's manage-labels button was clicked.
    ManageLabels { account_id: i64 },
    /// The hover snooze button of a thread row was clicked (anchor = button position).
    SnoozeRequested { account_id: i64, thread: ThreadRow, position: Point<Pixels> },
    PaneChanged(Pane),
    ViewChanged(View),
    /// The active account changed (`None`: no accounts).
    AccountChanged(Option<i64>),
    /// Every raw backend event, after the shell has handled it.
    Backend(BackendEvent),
    /// The reconnect bar's Review button (several accounts need reconnecting).
    ReviewReconnect,
    /// Print the open thread (the `Print` shortcut); the OS integration owns the actual printing.
    PrintThread { account_id: i64, thread: ThreadRow, messages: Vec<MessageRow> },
    /// An attachment chip was clicked: show the full-window preview (owned by `os::preview`).
    PreviewAttachment { account_id: i64, message_id: String, attachment: AttachmentMeta },
}

impl EventEmitter<MailAppEvent> for MailApp {}

pub type UndoFn = Box<dyn FnOnce(&mut MailApp, &mut Context<MailApp>)>;

pub struct Toast {
    pub id: u64,
    pub message: String,
    pub undo: Option<UndoFn>,
}

#[derive(Default)]
pub(crate) struct Busy {
    pub list: u32,
    pub refresh: u32,
    pub remote: u32,
    pub reader: u32,
}

impl Busy {
    pub fn any(&self) -> bool {
        self.list + self.refresh + self.remote + self.reader > 0
    }
}

/// How long a toast stays up.
const TOAST_MS: u64 = 3500;
/// A load must last this long before its spinner appears (a local read should never flash one).
const SPINNER_DELAY_MS: u64 = 180;
/// Matches the removal fade of a row before it leaves the list.
const REMOVE_ANIM_MS: u64 = 140;

pub struct MailApp {
    pub(crate) backend: Arc<dyn MailBackend>,
    pub(crate) settings: Settings,
    pub(crate) accounts: Vec<AccountRow>,
    pub(crate) accounts_loaded: bool,
    pub(crate) active: Option<i64>,
    pub(crate) unread: BTreeMap<i64, u32>,
    pub(crate) pane: Pane,
    pub(crate) view: View,
    pub(crate) labels: Vec<LabelRow>,
    pub(crate) counts: ViewCounts,
    pub(crate) threads: Vec<ThreadRow>,
    pub(crate) total: u32,
    pub(crate) page: u32,
    pub(crate) drafts: Vec<DraftRow>,
    pub(crate) snoozed: Vec<SnoozedThread>,
    pub(crate) backfill_done: bool,
    pub(crate) sel: Selection,
    pub(crate) removing: HashSet<String>,
    pub(crate) rows: Vec<ListRow>,
    pub(crate) list_state: ListState,
    pub(crate) reader: Entity<ReaderView>,
    pub(crate) open_thread_id: Option<String>,
    pub(crate) toast: Option<Toast>,
    toast_seq: u64,
    pub(crate) busy: Busy,
    pub(crate) list_spinner_ready: bool,
    pub(crate) add_account_busy: bool,
    pub(crate) account_menu_open: bool,
    /// Header note under the toolbar (search status), set via [`MailApp::set_list_note`].
    pub(crate) list_note: Option<String>,
    pub(crate) search_slot: Option<AnyView>,
    pub(crate) settings_slot: Option<AnyView>,
    pub(crate) pane_slots: HashMap<Pane, AnyView>,
    pub(crate) overlays: Vec<AnyView>,
    load_gen: u64,
    open_gen: u64,
    pending_open: Option<(i64, String)>,
    /// A `mailto:` seed that arrived before any account was active; composed once one is.
    pending_seed: Option<ComposeSeed>,
    reconnecting: bool,
}

impl MailApp {
    /// Builds the root view and starts the initial load plus the backend event pump.
    pub fn new(backend: Arc<dyn MailBackend>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let weak = cx.weak_entity();
        let reader = cx.new(|cx| ReaderView::new(backend.clone(), weak, cx));
        let mut app = Self {
            backend: backend.clone(),
            settings: Settings::default(),
            accounts: Vec::new(),
            accounts_loaded: false,
            active: None,
            unread: BTreeMap::new(),
            pane: Pane::Mail,
            view: View::Inbox,
            labels: Vec::new(),
            counts: ViewCounts::default(),
            threads: Vec::new(),
            total: 0,
            page: 0,
            drafts: Vec::new(),
            snoozed: Vec::new(),
            backfill_done: false,
            sel: Selection::default(),
            removing: HashSet::new(),
            rows: Vec::new(),
            list_state: ListState::new(0, ListAlignment::Top, px(600.0)),
            reader,
            open_thread_id: None,
            toast: None,
            toast_seq: 0,
            busy: Busy::default(),
            list_spinner_ready: false,
            add_account_busy: false,
            account_menu_open: false,
            list_note: None,
            search_slot: None,
            settings_slot: None,
            pane_slots: HashMap::new(),
            overlays: Vec::new(),
            load_gen: 0,
            open_gen: 0,
            pending_open: None,
            pending_seed: None,
            reconnecting: false,
        };
        theme::apply(&app.settings, cx);
        theme::apply_ui_scale(&app.settings, window);
        // Follow the OS light/dark switch while the theme setting is `System`.
        cx.observe_window_appearance(window, |this, window, cx| {
            theme::apply(&this.settings, cx);
            theme::apply_ui_scale(&this.settings, window);
            cx.notify();
        })
        .detach();
        app.start_event_pump(window, cx);
        app.load_initial(cx);
        app
    }

    // --- plumbing --------------------------------------------------------------------------------

    /// Runs `work` against the backend on a background thread, then `done` on the UI thread.
    pub(crate) fn run_bg<R: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        work: impl FnOnce(Arc<dyn MailBackend>) -> R + Send + 'static,
        done: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
    ) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { work(backend) }).await;
            this.update(cx, |this, cx| done(this, result, cx)).ok();
        })
        .detach();
    }

    fn start_event_pump(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = self.backend.subscribe();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let rx = rx.clone();
                let Some(event) = cx.background_spawn(async move { rx.recv().ok() }).await else { break };
                let alive = this.update_in(cx, |this, window, cx| this.handle_backend_event(event, window, cx));
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn load_initial(&mut self, cx: &mut Context<Self>) {
        self.run_bg(
            cx,
            |b| b.get_settings(),
            |this, settings, cx| {
                if let Ok(s) = settings {
                    this.settings = s;
                    this.apply_settings_side_effects(cx);
                }
            },
        );
        self.reload_accounts(cx);
        self.reload_unread(cx);
    }

    fn apply_settings_side_effects(&mut self, cx: &mut Context<Self>) {
        i18n::set_language(self.settings.app_language);
        theme::apply(&self.settings, cx);
        self.list_state.remeasure();
        cx.notify();
    }

    /// Re-applies the UI scale; the window is only reachable from a render or event handler.
    pub(crate) fn sync_window_scale(&mut self, window: &mut Window) {
        theme::apply_ui_scale(&self.settings, window);
    }

    fn handle_backend_event(&mut self, event: BackendEvent, window: &mut Window, cx: &mut Context<Self>) {
        match &event {
            BackendEvent::StoreChanged(ev) => self.handle_store_changed(ev.scope, ev.account_id, cx),
            BackendEvent::OpenThread { account_id, thread_id } => {
                if self.active == Some(*account_id) {
                    self.open_thread(*account_id, thread_id.clone(), cx);
                } else {
                    self.pending_open = Some((*account_id, thread_id.clone()));
                    self.select_account(*account_id, cx);
                }
            }
            BackendEvent::MailtoSeed(seed) => self.compose_mailto((**seed).clone(), cx),
            BackendEvent::TransferDone { subject, target_email } => {
                self.toast(t_args("transfer.copied", &[("subject", subject), ("email", target_email)]), cx);
            }
            BackendEvent::FocusWindow => window.activate_window(),
            BackendEvent::NotificationSound(_) => {}
        }
        cx.emit(MailAppEvent::Backend(event));
    }

    fn handle_store_changed(&mut self, scope: StoreScope, account_id: Option<i64>, cx: &mut Context<Self>) {
        let is_active = account_id.is_some() && account_id == self.active;
        match scope {
            StoreScope::Accounts => self.reload_accounts(cx),
            StoreScope::Threads => {
                self.reload_unread(cx);
                if is_active {
                    self.reload_labels(cx);
                    self.reload_counts(cx);
                    // Sync-driven reload holds the current page instead of yanking back to page 1.
                    self.load_view(self.page * self.settings.page_size.value(), cx);
                }
            }
            StoreScope::Labels if is_active => self.reload_labels(cx),
            StoreScope::Drafts if is_active => {
                if self.view == View::Drafts {
                    self.reload_drafts(cx);
                }
                self.reload_counts(cx);
            }
            StoreScope::Snoozes if is_active => {
                if self.view == View::Snoozed {
                    self.reload_snoozed(cx);
                }
                self.reload_counts(cx);
            }
            StoreScope::Sync if is_active => self.reload_sync_status(cx),
            StoreScope::Settings => self.run_bg(
                cx,
                |b| b.get_settings(),
                |this, s, cx| {
                    if let Ok(s) = s {
                        this.settings = s;
                        this.apply_settings_side_effects(cx);
                    }
                },
            ),
            _ => {}
        }
    }

    // --- loading ---------------------------------------------------------------------------------

    pub(crate) fn begin_list_load(&mut self, cx: &mut Context<Self>) {
        self.busy.list += 1;
        if self.busy.list == 1 {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(SPINNER_DELAY_MS)).await;
                this.update(cx, |this, cx| {
                    if this.busy.list > 0 {
                        this.list_spinner_ready = true;
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    pub(crate) fn end_list_load(&mut self, cx: &mut Context<Self>) {
        self.busy.list = self.busy.list.saturating_sub(1);
        if self.busy.list == 0 {
            self.list_spinner_ready = false;
        }
        cx.notify();
    }

    fn reload_accounts(&mut self, cx: &mut Context<Self>) {
        self.run_bg(
            cx,
            |b| b.list_accounts(),
            |this, accounts, cx| {
                let Ok(accounts) = accounts else { return };
                this.accounts = accounts;
                this.accounts_loaded = true;
                // A removed active account falls back to the first remaining one.
                let keep = this.active.is_some_and(|id| this.accounts.iter().any(|a| a.id == id));
                if !keep {
                    let next = this.accounts.first().map(|a| a.id);
                    match next {
                        Some(id) => this.select_account(id, cx),
                        None => this.clear_account(cx),
                    }
                }
                cx.notify();
            },
        );
    }

    pub(crate) fn reload_unread(&mut self, cx: &mut Context<Self>) {
        self.run_bg(
            cx,
            |b| b.unread_counts(),
            |this, counts, cx| {
                if let Ok(counts) = counts {
                    this.unread = counts;
                    cx.notify();
                }
            },
        );
    }

    pub(crate) fn reload_labels(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        self.run_bg(
            cx,
            move |b| b.list_labels(account),
            move |this, labels, cx| {
                if this.active == Some(account)
                    && let Ok(labels) = labels
                {
                    this.labels = labels;
                    this.push_reader_context(cx);
                    cx.notify();
                }
            },
        );
    }

    pub(crate) fn reload_counts(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        self.run_bg(
            cx,
            move |b| b.view_counts(account),
            move |this, counts, cx| {
                if this.active == Some(account)
                    && let Ok(counts) = counts
                {
                    this.counts = counts;
                    cx.notify();
                }
            },
        );
    }

    fn reload_sync_status(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        self.run_bg(
            cx,
            move |b| b.sync_status(account),
            move |this, status, cx| {
                if this.active == Some(account)
                    && let Ok(s) = status
                {
                    this.backfill_done = s.backfill_done;
                    cx.notify();
                }
            },
        );
    }

    pub(crate) fn reload_drafts(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        self.begin_list_load(cx);
        self.run_bg(
            cx,
            move |b| b.list_drafts(account),
            move |this, drafts, cx| {
                this.end_list_load(cx);
                if this.active == Some(account)
                    && this.view == View::Drafts
                    && let Ok(d) = drafts
                {
                    this.drafts = d;
                    cx.notify();
                }
            },
        );
    }

    pub(crate) fn reload_snoozed(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        self.begin_list_load(cx);
        self.run_bg(
            cx,
            move |b| b.list_snoozed(account),
            move |this, snoozed, cx| {
                this.end_list_load(cx);
                if this.active == Some(account)
                    && this.view == View::Snoozed
                    && let Ok(s) = snoozed
                {
                    this.snoozed = s;
                    cx.notify();
                }
            },
        );
    }

    /// Loads the current view at `offset`. Only the newest load applies; a page that fell off the end
    /// (e.g. after a bulk archive) is clamped to the last non-empty one and re-requested.
    pub(crate) fn load_view(&mut self, offset: u32, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        self.load_gen += 1;
        let gen_ = self.load_gen;
        let page_size = self.settings.page_size.value();
        let inbox_type = self.settings.inbox_type;
        match self.view.clone() {
            View::Inbox => {
                self.begin_list_load(cx);
                self.run_bg(
                    cx,
                    move |b| b.list_threads(account, offset, Some(page_size), inbox_type),
                    move |this, page, cx| this.apply_page(gen_, account, offset, page, cx),
                );
            }
            View::Label { label_id, .. } => {
                self.begin_list_load(cx);
                self.run_bg(
                    cx,
                    move |b| b.list_threads_by_label(account, &label_id, offset, Some(page_size)),
                    move |this, page, cx| this.apply_page(gen_, account, offset, page, cx),
                );
            }
            View::Drafts => {
                self.set_threads(Vec::new(), cx);
                self.reload_drafts(cx);
            }
            View::Snoozed => {
                self.set_threads(Vec::new(), cx);
                self.reload_snoozed(cx);
            }
            // Search results are pushed in by whoever runs the search (`show_search_results`).
            View::Search { .. } | View::Settings => {}
        }
    }

    fn apply_page(&mut self, gen_: u64, account: i64, offset: u32, page: anyhow::Result<ThreadPage>, cx: &mut Context<Self>) {
        self.end_list_load(cx);
        if gen_ != self.load_gen || self.active != Some(account) {
            return;
        }
        let Ok(page) = page else { return };
        let page_size = self.settings.page_size.value();
        let requested = offset / page_size.max(1);
        let clamped = clamp_page(i64::from(requested), page.total, page_size);
        if clamped != requested {
            self.page = clamped;
            self.load_view(clamped * page_size, cx);
            return;
        }
        self.total = page.total;
        self.set_threads(page.threads, cx);
    }

    /// Replaces the loaded page and rebuilds the grouped row list.
    pub(crate) fn set_threads(&mut self, threads: Vec<ThreadRow>, cx: &mut Context<Self>) {
        self.threads = threads;
        self.rebuild_rows();
        self.push_reader_context(cx);
        cx.notify();
    }

    pub(crate) fn rebuild_rows(&mut self) {
        let inbox_type = if self.view == View::Inbox { self.settings.inbox_type } else { InboxType::Default };
        let rows = build_rows(&self.threads, inbox_type, chrono::Local::now().timestamp_millis());
        if rows != self.rows {
            self.list_state.reset(rows.len());
            self.rows = rows;
        }
    }

    /// Thread ids in visible (grouped) order, for range selection and keyboard navigation.
    pub(crate) fn ordered_ids(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter_map(|r| match r {
                ListRow::Thread(i) => self.threads.get(*i).map(|t| t.id.clone()),
                ListRow::Header(_) => None,
            })
            .collect()
    }

    fn clear_account(&mut self, cx: &mut Context<Self>) {
        self.active = None;
        self.threads.clear();
        self.rebuild_rows();
        self.labels.clear();
        self.counts = ViewCounts::default();
        self.total = 0;
        self.close_thread(cx);
        cx.emit(MailAppEvent::AccountChanged(None));
        cx.notify();
    }

    // --- account / view / paging ------------------------------------------------------------------

    /// Switches the active account: resets the view to Inbox and reloads everything for it.
    pub fn select_account(&mut self, account: i64, cx: &mut Context<Self>) {
        self.active = Some(account);
        self.account_menu_open = false;
        self.threads.clear();
        self.rebuild_rows();
        self.drafts.clear();
        self.snoozed.clear();
        self.labels.clear();
        self.counts = ViewCounts::default();
        self.view = View::Inbox;
        self.page = 0;
        self.total = 0;
        self.backfill_done = false;
        self.sel = Selection::default();
        self.list_note = None;
        self.close_thread(cx);
        self.load_view(0, cx);
        self.reload_labels(cx);
        self.reload_counts(cx);
        self.reload_sync_status(cx);
        self.refresh_inbox_tracked(cx);
        cx.emit(MailAppEvent::AccountChanged(Some(account)));
        cx.emit(MailAppEvent::ViewChanged(View::Inbox));
        if let Some((acc, thread)) = self.pending_open.take_if(|(acc, _)| *acc == account) {
            self.open_thread(acc, thread, cx);
        }
        if let Some(seed) = self.pending_seed.take() {
            cx.emit(MailAppEvent::Compose { account_id: account, seed });
        }
        cx.notify();
    }

    /// Opens a composer for a `mailto:` seed (first-launch argv or a later instance). Before any
    /// account is active (startup, empty state) the seed waits until one is selected.
    pub fn compose_mailto(&mut self, seed: ComposeSeed, cx: &mut Context<Self>) {
        match self.active {
            Some(account_id) => cx.emit(MailAppEvent::Compose { account_id, seed }),
            None => self.pending_seed = Some(seed),
        }
    }

    fn refresh_inbox_tracked(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        self.busy.refresh += 1;
        self.run_bg(
            cx,
            move |b| b.refresh_inbox(account),
            |this, r, cx| {
                this.busy.refresh = this.busy.refresh.saturating_sub(1);
                if let Err(e) = r {
                    log::warn!("refresh failed: {e:#}");
                }
                cx.notify();
            },
        );
    }

    /// Opens a sidebar view (system view, label, drafts, snoozed, settings) and loads it from page 0.
    pub fn select_view(&mut self, view: View, cx: &mut Context<Self>) {
        if view == View::Settings && self.active.is_none() {
            // App-wide settings (appearance, language, notifications) work before the first account.
            self.view = view.clone();
            cx.emit(MailAppEvent::ViewChanged(view));
            cx.notify();
            return;
        }
        let Some(account) = self.active else { return };
        self.view = view.clone();
        self.page = 0;
        self.sel = Selection::default();
        self.list_note = None;
        self.close_thread(cx);
        self.load_view(0, cx);
        match &view {
            View::Label { label_id, .. } => {
                let user = self.labels.iter().any(|l| &l.id == label_id && l.kind == gn_core::LabelType::User);
                if label_id == "SPAM" || label_id == "TRASH" || user {
                    self.refresh_label_tracked(account, label_id.clone(), cx);
                }
            }
            View::Drafts => {
                self.busy.refresh += 1;
                self.run_bg(
                    cx,
                    move |b| b.refresh_drafts(account),
                    |this, _, cx| {
                        this.busy.refresh = this.busy.refresh.saturating_sub(1);
                        cx.notify();
                    },
                );
            }
            _ => {}
        }
        cx.emit(MailAppEvent::ViewChanged(view));
        cx.notify();
    }

    fn refresh_label_tracked(&mut self, account: i64, label: String, cx: &mut Context<Self>) {
        self.busy.refresh += 1;
        self.run_bg(
            cx,
            move |b| b.refresh_label(account, &label),
            |this, _, cx| {
                this.busy.refresh = this.busy.refresh.saturating_sub(1);
                cx.notify();
            },
        );
    }

    /// Shows externally produced search results (the search bar runs `search_local`/`search_remote`).
    /// `searching` keeps the list's "Searching Gmail…" note and spinner until the caller finishes.
    pub fn show_search_results(&mut self, query: String, threads: Vec<ThreadRow>, searching: bool, cx: &mut Context<Self>) {
        let changed = self.view != (View::Search { query: query.clone() });
        self.view = View::Search { query: query.clone() };
        self.page = 0;
        if changed {
            self.sel = Selection::default();
            self.close_thread(cx);
        }
        self.busy.remote = u32::from(searching);
        self.list_note = if searching {
            Some(t("list.searchingGmail"))
        } else if !self.backfill_done {
            Some(t("list.stillIndexing"))
        } else {
            None
        };
        self.set_threads(threads, cx);
        if changed {
            cx.emit(MailAppEvent::ViewChanged(self.view.clone()));
        }
    }

    /// Leaves search and returns to the inbox.
    pub fn clear_search(&mut self, cx: &mut Context<Self>) {
        if matches!(self.view, View::Search { .. }) {
            self.busy.remote = 0;
            self.select_view(View::Inbox, cx);
        }
    }

    /// Sets the note line shown under the list toolbar (`None` clears it).
    pub fn set_list_note(&mut self, note: Option<String>, cx: &mut Context<Self>) {
        self.list_note = note;
        cx.notify();
    }

    pub fn goto_page(&mut self, page: u32, cx: &mut Context<Self>) {
        let paginated = matches!(self.view, View::Inbox | View::Label { .. });
        if !paginated || self.active.is_none() {
            return;
        }
        self.page = page;
        self.sel = Selection::default();
        self.load_view(page * self.settings.page_size.value(), cx);
        cx.notify();
    }

    pub(crate) fn has_prev_page(&self) -> bool {
        matches!(self.view, View::Inbox | View::Label { .. }) && self.page > 0
    }

    pub(crate) fn has_next_page(&self) -> bool {
        matches!(self.view, View::Inbox | View::Label { .. }) && (self.page + 1) * self.settings.page_size.value() < self.total
    }

    /// Reloads the current view from the local store, holding the current page.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.load_view(self.page * self.settings.page_size.value(), cx);
    }

    /// The toolbar refresh button: a real Gmail fetch for Inbox/fetchable labels/drafts, a local reload
    /// for everything else.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        use gn_core::refresh_kind::{RefreshKind, refresh_kind_for};
        let Some(account) = self.active else { return };
        match (refresh_kind_for(&self.view, &self.labels), self.view.clone()) {
            (RefreshKind::Inbox, _) => self.refresh_inbox_tracked(cx),
            (RefreshKind::Label, View::Label { label_id, .. }) => self.refresh_label_tracked(account, label_id, cx),
            (_, View::Drafts) => {
                self.busy.refresh += 1;
                self.run_bg(
                    cx,
                    move |b| b.refresh_drafts(account),
                    |this, _, cx| {
                        this.busy.refresh = this.busy.refresh.saturating_sub(1);
                        cx.notify();
                    },
                );
            }
            (_, View::Snoozed) => self.reload_snoozed(cx),
            _ => self.reload(cx),
        }
        cx.notify();
    }

    // --- selection ---------------------------------------------------------------------------------

    /// Multi-select: toggle one row or range from the anchor. Neither opens the thread.
    pub fn select_thread(&mut self, thread_id: &str, mode: gn_core::selection::SelectionMode, cx: &mut Context<Self>) {
        let ordered = self.ordered_ids();
        self.sel = self.sel.apply(&ordered, thread_id, mode);
        cx.notify();
    }

    pub fn toggle_select_all(&mut self, cx: &mut Context<Self>) {
        let all = !self.threads.is_empty() && self.threads.iter().all(|t| self.sel.selected.contains(&t.id));
        self.sel = Selection {
            selected: if all { Default::default() } else { self.threads.iter().map(|t| t.id.clone()).collect() },
            anchor: None,
        };
        cx.notify();
    }

    pub fn selected_thread_ids(&self) -> Vec<String> {
        self.ordered_ids().into_iter().filter(|id| self.sel.selected.contains(id)).collect()
    }

    /// Opens the thread after/before the open one in list order (keyboard `j`/`k`).
    pub fn select_next_thread(&mut self, cx: &mut Context<Self>) {
        self.step_thread(1, cx);
    }

    pub fn select_prev_thread(&mut self, cx: &mut Context<Self>) {
        self.step_thread(-1, cx);
    }

    fn step_thread(&mut self, delta: isize, cx: &mut Context<Self>) {
        let (Some(account), ids) = (self.active, self.ordered_ids()) else { return };
        if ids.is_empty() {
            return;
        }
        let cur = self.open_thread_id.as_ref().and_then(|id| ids.iter().position(|i| i == id));
        let next = match cur {
            Some(i) => (i as isize + delta).clamp(0, ids.len() as isize - 1) as usize,
            None => 0,
        };
        self.open_thread(account, ids[next].clone(), cx);
    }

    // --- reader ------------------------------------------------------------------------------------

    /// Opens a thread in the reader (fetching from Gmail on a cache miss). The previously open thread
    /// stays on screen until the new one lands; unread threads are marked read.
    pub fn open_thread(&mut self, account: i64, thread_id: String, cx: &mut Context<Self>) {
        if self.active != Some(account) {
            return;
        }
        self.open_gen += 1;
        let gen_ = self.open_gen;
        self.open_thread_id = Some(thread_id.clone());
        self.busy.reader += 1;
        self.reader.update(cx, |r, cx| r.set_loading(true, cx));
        let id = thread_id.clone();
        self.run_bg(
            cx,
            move |b| b.open_thread(account, &id),
            move |this, result, cx| {
                this.busy.reader = this.busy.reader.saturating_sub(1);
                if gen_ != this.open_gen || this.active != Some(account) {
                    this.reader.update(cx, |r, cx| r.set_loading(this.busy.reader > 0, cx));
                    return;
                }
                match result {
                    Ok(opened) => {
                        let unread = opened.thread.unread;
                        let id = opened.thread.id.clone();
                        let view = this.view.clone();
                        let labels = this.labels.clone();
                        let settings = this.settings.clone();
                        this.reader.update(cx, |r, cx| {
                            r.set_loading(false, cx);
                            r.set_thread(account, opened, view, labels, settings, cx);
                        });
                        if unread {
                            this.patch_row(&id, |t| t.unread = false);
                            this.run_bg(cx, move |b| b.set_thread_read(account, &id, true), |_, _, _| {});
                        }
                    }
                    Err(e) => {
                        log::error!("open failed: {e:#}");
                        this.reader.update(cx, |r, cx| r.set_loading(false, cx));
                        this.open_thread_id = None;
                        this.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx);
                    }
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    pub fn close_thread(&mut self, cx: &mut Context<Self>) {
        self.open_gen += 1;
        self.open_thread_id = None;
        self.busy.reader = 0;
        self.reader.update(cx, |r, cx| r.clear(cx));
        cx.notify();
    }

    pub fn open_thread_id(&self) -> Option<&str> {
        self.open_thread_id.as_deref()
    }

    /// Pushes labels/view/settings the reader depends on (called after they change).
    pub(crate) fn push_reader_context(&mut self, cx: &mut Context<Self>) {
        let (view, labels, settings) = (self.view.clone(), self.labels.clone(), self.settings.clone());
        self.reader.update(cx, |r, cx| r.set_context(view, labels, settings, cx));
    }

    /// Mutates the loaded row and the reader's copy of the thread in place (no reload).
    pub(crate) fn patch_row(&mut self, thread_id: &str, patch: impl Fn(&mut ThreadRow)) {
        if let Some(row) = self.threads.iter_mut().find(|t| t.id == thread_id) {
            patch(row);
        }
    }

    // --- panes, sidebar, settings ------------------------------------------------------------------

    pub fn set_pane(&mut self, pane: Pane, cx: &mut Context<Self>) {
        if self.pane != pane {
            self.pane = pane;
            cx.emit(MailAppEvent::PaneChanged(pane));
            cx.notify();
        }
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.update_settings(|s| s.sidebar_collapsed = !s.sidebar_collapsed, cx);
    }

    /// Optimistically applies a settings change (theme, language, density, ...) and persists it.
    pub fn update_settings(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let before = self.settings.clone();
        change(&mut self.settings);
        let next = self.settings.clone();
        if next == before {
            return;
        }
        let reload_list = next.page_size != before.page_size || next.inbox_type != before.inbox_type;
        self.apply_settings_side_effects(cx);
        self.push_reader_context(cx);
        if reload_list {
            self.page = 0;
            self.load_view(0, cx);
        }
        self.run_bg(
            cx,
            move |b| b.set_settings(next),
            move |this, result, cx| match result {
                Ok(stored) => {
                    if stored != this.settings {
                        this.settings = stored;
                        this.apply_settings_side_effects(cx);
                    }
                }
                Err(e) => {
                    this.settings = before;
                    this.apply_settings_side_effects(cx);
                    this.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx);
                }
            },
        );
    }

    // --- accounts ----------------------------------------------------------------------------------

    pub fn add_account(&mut self, cx: &mut Context<Self>) {
        if self.add_account_busy {
            return;
        }
        self.add_account_busy = true;
        self.account_menu_open = false;
        self.run_bg(
            cx,
            |b| b.add_account(),
            |this, result, cx| {
                this.add_account_busy = false;
                if let Err(e) = result {
                    this.toast(t_args("error.addAccount", &[("error", &format!("{e:#}"))]), cx);
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Targeted reconnect of one disconnected account; failures surface as a toast. Guarded so a
    /// double click cannot open two consent tabs.
    pub fn reconnect_account(&mut self, account: i64, cx: &mut Context<Self>) {
        use gn_core::ReconnectResult as R;
        if self.reconnecting {
            return;
        }
        self.reconnecting = true;
        self.account_menu_open = false;
        self.run_bg(
            cx,
            move |b| b.reconnect_account(account),
            |this, result, cx| {
                this.reconnecting = false;
                let message = match result {
                    Ok(R::Ok { .. }) => None,
                    Ok(R::WrongAccount { expected, actual }) => {
                        Some(t_args("reconnect.wrongAccount", &[("expected", &expected), ("actual", &actual)]))
                    }
                    Ok(R::UnknownAccount) => Some(t("reconnect.unknownAccount")),
                    Ok(R::Failed { message }) => Some(t_args("reconnect.failed", &[("error", &message)])),
                    Err(e) => Some(t_args("reconnect.failed", &[("error", &format!("{e:#}"))])),
                };
                if let Some(m) = message {
                    this.toast(m, cx);
                }
            },
        );
    }

    pub fn toggle_account_mute(&mut self, account: i64, cx: &mut Context<Self>) {
        let Some(muted) = self.accounts.iter().find(|a| a.id == account).map(|a| a.notifications_muted) else { return };
        if let Some(a) = self.accounts.iter_mut().find(|a| a.id == account) {
            a.notifications_muted = !muted;
        }
        cx.notify();
        self.run_bg(cx, move |b| b.set_muted(account, !muted), |_, _, _| {});
    }

    // --- toasts ------------------------------------------------------------------------------------

    /// Shows a transient message (replacing any current toast).
    pub fn toast(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.set_toast(message.into(), None, cx);
    }

    /// Shows a message with an Undo button that runs `undo` at most once.
    pub fn toast_with_undo(&mut self, message: impl Into<String>, undo: UndoFn, cx: &mut Context<Self>) {
        self.set_toast(message.into(), Some(undo), cx);
    }

    fn set_toast(&mut self, message: String, undo: Option<UndoFn>, cx: &mut Context<Self>) {
        self.toast_seq += 1;
        let id = self.toast_seq;
        self.toast = Some(Toast { id, message, undo });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(TOAST_MS)).await;
            this.update(cx, |this, cx| {
                if this.toast.as_ref().is_some_and(|t| t.id == id) {
                    this.toast = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn dismiss_toast(&mut self, cx: &mut Context<Self>) {
        self.toast = None;
        cx.notify();
    }

    /// Runs the current toast's undo (Gmail's `z`). Returns whether there was one.
    pub fn run_undo(&mut self, cx: &mut Context<Self>) -> bool {
        let undo = self.toast.take().and_then(|t| t.undo);
        cx.notify();
        match undo {
            Some(f) => {
                f(self, cx);
                true
            }
            None => false,
        }
    }

    pub(crate) fn schedule_row_removal(&mut self, thread_id: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(REMOVE_ANIM_MS)).await;
            this.update(cx, |this, cx| {
                if this.removing.remove(&thread_id) {
                    this.threads.retain(|t| t.id != thread_id);
                    this.rebuild_rows();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // --- slots & queries ---------------------------------------------------------------------------

    /// Adds a full-window overlay view (context menus, modals) painted above the whole shell. The
    /// view itself decides whether it draws anything; an idle overlay must render an empty element.
    pub fn add_overlay(&mut self, view: AnyView, cx: &mut Context<Self>) {
        self.overlays.push(view);
        cx.notify();
    }

    /// Installs the header search bar (any view; it is laid out in the centre of the header).
    pub fn set_search_slot(&mut self, view: Option<AnyView>, cx: &mut Context<Self>) {
        self.search_slot = view;
        cx.notify();
    }

    /// Installs the settings screen rendered in place of the list/reader while `View::Settings` is active.
    pub fn set_settings_slot(&mut self, view: Option<AnyView>, cx: &mut Context<Self>) {
        self.settings_slot = view;
        cx.notify();
    }

    /// Installs the web pane shown when the rail selects `pane` (Chat/Meet/Calendar).
    pub fn set_pane_slot(&mut self, pane: Pane, view: Option<AnyView>, cx: &mut Context<Self>) {
        match view {
            Some(v) => self.pane_slots.insert(pane, v),
            None => self.pane_slots.remove(&pane),
        };
        cx.notify();
    }

    /// Installs the composer rendered inline under the last message (a reply to the open thread).
    pub fn set_inline_composer(&mut self, view: Option<AnyView>, cx: &mut Context<Self>) {
        self.reader.update(cx, |r, cx| r.set_inline_composer(view, cx));
    }

    pub fn backend(&self) -> &Arc<dyn MailBackend> {
        &self.backend
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn accounts(&self) -> &[AccountRow] {
        &self.accounts
    }

    pub fn active_account(&self) -> Option<i64> {
        self.active
    }

    pub fn active_account_email(&self) -> Option<&str> {
        self.active.and_then(|id| self.accounts.iter().find(|a| a.id == id)).map(|a| a.email.as_str())
    }

    pub fn view(&self) -> &View {
        &self.view
    }

    pub fn threads(&self) -> &[ThreadRow] {
        &self.threads
    }

    pub fn labels(&self) -> &[LabelRow] {
        &self.labels
    }

    pub fn pane(&self) -> Pane {
        self.pane
    }
}
