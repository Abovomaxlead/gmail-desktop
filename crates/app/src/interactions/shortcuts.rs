//! Keyboard shortcuts: turns a gpui keystroke into a `gn_core::shortcut_engine` input (the TS
//! `handleKeyDown` of `App.tsx`), routes it, and performs the resulting `ShortcutAction` on the
//! `MailApp`. The routing glue is pure ([`route_keystroke`]) and unit tested; [`Host::perform`] holds
//! the per-action behaviour ported from the big `switch` in the TS app.

use std::sync::atomic::{AtomicBool, Ordering};

use gn_core::folder_chip::{FolderChipKind, folder_chip_for};
use gn_core::selection::{SelectFilter, SelectionMode, select_where};
use gn_core::settings::{Settings, ShortcutScheme};
use gn_core::shortcut_engine::{
    PendingPrefix, RouteResult, ShortcutInput, ShortcutPlatform, ShortcutUiState, route_shortcut,
};
use gn_core::shortcuts::{SchemeOverrides, ShortcutAction};
use gn_core::snooze_presets::{SnoozePresetId, snooze_presets};
use gn_core::undo_send::undo_target;
use gn_core::view::View;
use gn_core::{BulkAction, ThreadRow};
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;

use super::Host;
use super::cheat_sheet::CheatSheet;
use super::move_to::MoveToMenu;
use crate::app::{MailApp, MailAppEvent};
use crate::i18n::{t, t_args};
use crate::logic::Selection;

/// Set by the composer while one of its fields is open in the main window: the router stays inert
/// (the engine's `composer_open` rule) so letters typed there never trigger actions.
static COMPOSER_OPEN: AtomicBool = AtomicBool::new(false);

pub fn set_composer_open(open: bool) {
    COMPOSER_OPEN.store(open, Ordering::Relaxed);
}

/// Set by views outside this module that own the keyboard while open (the shortcut editor records
/// raw keys): the router stays inert (the engine's `overlay_open` rule).
static EXTERNAL_OVERLAY_OPEN: AtomicBool = AtomicBool::new(false);

pub fn set_overlay_open(open: bool) {
    EXTERNAL_OVERLAY_OPEN.store(open, Ordering::Relaxed);
}

/// Everything the router needs besides the keystroke.
pub struct RouteCtx<'a> {
    pub enabled: bool,
    pub scheme: ShortcutScheme,
    pub overrides: Option<&'a SchemeOverrides>,
    pub ui: ShortcutUiState,
    pub in_input: bool,
    pub platform: ShortcutPlatform,
    pub now: i64,
}

/// The key name the engine expects: the produced character for printable keys (so `#`, `?`, `I` match
/// the tables regardless of layout), DOM-style names for the rest.
pub fn engine_key(ks: &Keystroke) -> String {
    let m = ks.modifiers;
    let named = match ks.key.as_str() {
        "escape" => "Escape",
        "enter" => "Enter",
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "left" => "ArrowLeft",
        "right" => "ArrowRight",
        "backspace" => "Backspace",
        "delete" => "Delete",
        "insert" => "Insert",
        "space" => " ",
        "tab" => "Tab",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "shift" => "Shift",
        "control" => "Control",
        "alt" => "Alt",
        "platform" => "Meta",
        "function" => "Fn",
        _ => "",
    };
    if !named.is_empty() {
        return named.to_string();
    }
    let key = ks.key.as_str();
    if key.len() >= 2 && key.starts_with('f') && key[1..].chars().all(|c| c.is_ascii_digit()) {
        return key.to_uppercase();
    }
    // With Ctrl/Cmd held the platform reports no typed character; shift then upper-cases the letter
    // (Ctrl+Shift+V is the chord `V` + shift).
    if !(m.control || m.platform)
        && let Some(c) = ks.key_char.as_deref().filter(|c| !c.is_empty())
    {
        return c.to_string();
    }
    if m.shift { key.to_uppercase() } else { key.to_string() }
}

pub fn route_keystroke(ks: &Keystroke, ctx: &RouteCtx, pending: Option<&PendingPrefix>) -> RouteResult {
    let key = engine_key(ks);
    let m = ks.modifiers;
    route_shortcut(
        &ShortcutInput {
            key: &key,
            shift_key: m.shift,
            ctrl_key: m.control,
            meta_key: m.platform,
            alt_key: m.alt,
            in_input: ctx.in_input,
            shortcuts_enabled: ctx.enabled,
            scheme: ctx.scheme,
            platform: ctx.platform,
            now: ctx.now,
            overrides: ctx.overrides,
            ui_state: ctx.ui,
        },
        pending,
    )
}

/// The active scheme's user overrides.
fn overrides_for(settings: &Settings) -> &SchemeOverrides {
    match settings.shortcut_scheme {
        ShortcutScheme::Gmail => &settings.shortcut_overrides.gmail,
        ShortcutScheme::Outlook => &settings.shortcut_overrides.outlook,
    }
}

fn ui_state(app: &MailApp, outbox: &[gn_core::OutboxRow], now: i64, cx: &App) -> (ShortcutUiState, Option<ThreadRow>) {
    let opened = app.reader.read(cx).thread().cloned();
    let can_archive = opened
        .as_ref()
        .is_some_and(|t| matches!(folder_chip_for(&app.view, t, &app.labels).kind, FolderChipKind::Inbox));
    let ui = ShortcutUiState {
        has_open_thread: opened.is_some(),
        can_archive,
        has_search_query: matches!(app.view, View::Search { .. }),
        composer_open: COMPOSER_OPEN.load(Ordering::Relaxed),
        overlay_open: false,
        in_settings: app.view == View::Settings,
        has_selection: !app.sel.selected.is_empty(),
        can_undo: app.toast.as_ref().is_some_and(|t| t.undo.is_some()) || undo_target(outbox, now).is_some(),
    };
    (ui, opened)
}

impl Host {
    /// Routes one keystroke of the main window; returns whether it was consumed.
    pub(super) fn route_shortcut(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let now = chrono::Local::now().timestamp_millis();
        let app = self.app.read(cx);
        let settings = app.settings().clone();
        // A pending prefix must not survive a scheme switch: it may mean something else (or nothing).
        if self.scheme != settings.shortcut_scheme {
            self.scheme = settings.shortcut_scheme;
            self.pending = None;
        }
        let (mut ui, opened) = ui_state(app, &self.outbox, now, cx);
        ui.overlay_open = self.current.is_some() || self.reconnect.is_some() || EXTERNAL_OVERLAY_OPEN.load(Ordering::Relaxed);
        let ctx = RouteCtx {
            enabled: settings.shortcuts,
            scheme: settings.shortcut_scheme,
            overrides: Some(overrides_for(&settings)),
            ui,
            in_input: window.has_focused_input(cx),
            platform: ShortcutPlatform::current(),
            now,
        };
        let result = route_keystroke(ks, &ctx, self.pending.as_ref());
        self.pending = result.pending.clone();
        if let Some(action) = result.action {
            self.perform(action, opened, window, cx);
        }
        result.prevent_default
    }

    fn app_do(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut MailApp, &mut Context<MailApp>)) {
        self.app.update(cx, f);
    }

    /// The list-ordered neighbour of the open thread (`delta` -1/+1), `None` at an edge.
    fn neighbour(&self, id: &str, delta: isize, cx: &App) -> Option<String> {
        let ids = self.app.read(cx).ordered_ids();
        let at = ids.iter().position(|i| i == id)? as isize + delta;
        usize::try_from(at).ok().and_then(|i| ids.get(i).cloned())
    }

    pub(super) fn perform(&mut self, action: ShortcutAction, opened: Option<ThreadRow>, window: &mut Window, cx: &mut Context<Self>) {
        use ShortcutAction as A;
        let id = opened.as_ref().map(|t| t.id.clone());
        match action {
            A::Compose => self.app_do(cx, |app, cx| app.compose_new(cx)),
            A::FocusSearch => self.search.update(cx, |s, cx| s.focus(window, cx)),
            A::NextThread | A::PrevThread => {
                let next = action == A::NextThread;
                let ids = self.app.read(cx).ordered_ids();
                let target = match &id {
                    // Nothing open: `j` opens the first thread, `k` does nothing.
                    None => next.then(|| ids.first().cloned()).flatten(),
                    // Stay within the current page: no wrap at the edges.
                    Some(cur) => self.neighbour(cur, if next { 1 } else { -1 }, cx),
                };
                if let Some(target) = target {
                    self.app_do(cx, move |app, cx| {
                        if let Some(account) = app.active_account() {
                            app.open_thread(account, target, cx);
                        }
                    });
                }
            }
            A::Archive => self.on_open(id, cx, |app, id, cx| app.archive_thread(&id, cx)),
            A::Trash => self.on_open(id, cx, |app, id, cx| app.trash_thread(&id, cx)),
            A::Reply => self.on_open(id, cx, |app, id, cx| app.reply_thread(&id, false, cx)),
            A::ReplyAll => self.on_open(id, cx, |app, id, cx| app.reply_thread(&id, true, cx)),
            A::Forward => self.on_open(id, cx, |app, id, cx| app.forward_thread(&id, cx)),
            A::ToggleStar => {
                if let Some(thread) = opened {
                    self.app_do(cx, move |app, cx| app.toggle_star(&thread, cx));
                }
            }
            A::ReportSpam => self.on_open(id, cx, |app, id, cx| app.report_spam(&id, cx)),
            A::Mute => self.on_open(id, cx, |app, id, cx| app.mute_thread(&id, cx)),
            A::MarkImportant => self.on_open(id, cx, |app, id, cx| app.set_important(&id, true, cx)),
            A::MarkNotImportant => self.on_open(id, cx, |app, id, cx| app.set_important(&id, false, cx)),
            A::DeleteForever => {
                // Gmail's narrow OAuth scope cannot delete permanently, so the chord is a confirmed
                // trash; a thread already in the Trash is a silent no-op.
                if let Some(thread) = opened.filter(|t| !t.label_ids.iter().any(|l| l == "TRASH")) {
                    self.confirm(
                        t("confirm.deleteForever"),
                        true,
                        move |this, _, cx| {
                            let id = thread.id.clone();
                            this.app_do(cx, move |app, cx| app.trash_thread(&id, cx));
                        },
                        window,
                        cx,
                    );
                }
            }
            A::MoveTo => {
                if let Some(thread) = opened {
                    self.open_move_to(thread, window, cx);
                }
            }
            A::Print => {
                if let Some(thread) = opened {
                    self.print(thread, cx);
                }
            }
            A::SyncNow => {
                self.app_do(cx, |app, cx| {
                    app.busy.refresh += 1;
                    app.run_bg(
                        cx,
                        |b| b.sync_now(),
                        |app, _, cx| {
                            app.busy.refresh = app.busy.refresh.saturating_sub(1);
                            cx.notify();
                        },
                    );
                    app.toast(t("toast.syncNow"), cx);
                });
            }
            A::CloseThread => self.app_do(cx, |app, cx| app.close_thread(cx)),
            A::ClearSearch => self.app_do(cx, |app, cx| app.clear_search(cx)),
            A::GotoInbox => self.goto(View::Inbox, cx),
            A::GotoStarred => self.goto(View::Label { label_id: "STARRED".into(), label_name: t("folder.starred") }, cx),
            A::GotoSnoozed => self.goto(View::Snoozed, cx),
            A::GotoSent => self.goto(View::Label { label_id: "SENT".into(), label_name: t("folder.sent") }, cx),
            A::GotoDrafts => self.goto(View::Drafts, cx),
            A::GotoAll => self.goto(View::Label { label_id: "ARCHIVE".into(), label_name: t("folder.archive") }, cx),
            A::SelectThread => self.on_open(id, cx, |app, id, cx| app.select_thread(&id, SelectionMode::Toggle, cx)),
            A::SelectAll | A::SelectNone | A::SelectRead | A::SelectUnread => {
                let filter = match action {
                    A::SelectAll => SelectFilter::All,
                    A::SelectNone => SelectFilter::None,
                    A::SelectRead => SelectFilter::Read,
                    _ => SelectFilter::Unread,
                };
                self.app_do(cx, move |app, cx| {
                    // Like the toolbar's select-all: no single acted-on row, so no anchor.
                    app.sel = Selection { selected: select_where(&app.threads, filter), anchor: None };
                    cx.notify();
                });
            }
            A::MarkRead => {
                // The selection wins (same as the toolbar's bulk button); otherwise the open thread.
                let has_selection = !self.app.read(cx).sel.selected.is_empty();
                if has_selection {
                    self.app_do(cx, |app, cx| app.bulk_action(BulkAction::MarkRead, cx));
                } else if let Some(thread) = opened {
                    self.app_do(cx, move |app, cx| app.set_read(&thread.id, true, thread.unread, cx));
                }
            }
            A::MarkUnread => {
                if let Some(thread) = opened {
                    self.app_do(cx, move |app, cx| app.set_read(&thread.id, false, thread.unread, cx));
                }
            }
            A::Snooze => {
                let now = chrono::Local::now().timestamp_millis();
                let preset = snooze_presets(now).into_iter().find(|p| p.id == SnoozePresetId::Tomorrow);
                if let (Some(thread), Some(preset)) = (opened, preset) {
                    self.app_do(cx, move |app, cx| {
                        app.snooze_thread(&thread.id, preset.at, cx);
                        app.toast(t_args("shortcuts.toast.snoozed", &[("when", &t(preset.label_key))]), cx);
                    });
                }
            }
            A::Undo => self.undo(cx),
            A::OpenLabels => {
                if let Some(thread) = opened {
                    self.open_label_picker(thread, window, cx);
                }
            }
            A::ArchiveAndPrev | A::ArchiveAndNext => {
                if let Some(id) = id {
                    // The neighbour is resolved BEFORE archiving mutates the list; at an edge we just archive.
                    let neighbour = self.neighbour(&id, if action == A::ArchiveAndNext { 1 } else { -1 }, cx);
                    self.app_do(cx, move |app, cx| {
                        app.archive_thread(&id, cx);
                        if let (Some(n), Some(account)) = (neighbour, app.active_account()) {
                            app.open_thread(account, n, cx);
                        }
                    });
                }
            }
            A::OpenCheatSheet => self.open_cheat_sheet(window, cx),
        }
    }

    fn on_open(&self, id: Option<String>, cx: &mut Context<Self>, f: impl FnOnce(&mut MailApp, String, &mut Context<MailApp>)) {
        if let Some(id) = id {
            self.app_do(cx, move |app, cx| f(app, id, cx));
        }
    }

    fn goto(&self, view: View, cx: &mut Context<Self>) {
        self.app_do(cx, move |app, cx| app.select_view(view, cx));
    }

    /// Gmail's `z`: an action toast on screen is the more recent event and wins; otherwise cancel a
    /// send still inside its undo window and reopen it in the composer.
    fn undo(&mut self, cx: &mut Context<Self>) {
        let has_toast_undo = self.app.read(cx).toast.as_ref().is_some_and(|t| t.undo.is_some());
        if has_toast_undo {
            self.app_do(cx, |app, cx| {
                app.run_undo(cx);
            });
            return;
        }
        let now = chrono::Local::now().timestamp_millis();
        let Some(row) = undo_target(&self.outbox, now).cloned() else { return };
        self.app_do(cx, move |app, cx| {
            let account = row.account_id;
            app.run_bg(
                cx,
                move |b| b.cancel_outbox(account, row.id),
                move |_, result, cx| match result {
                    Ok(Some(payload)) => {
                        cx.emit(MailAppEvent::Compose { account_id: account, seed: gn_core::reply::payload_to_seed(&payload) });
                    }
                    Ok(None) => {}
                    Err(e) => log::error!("undo send failed: {e:#}"),
                },
            );
        });
    }

    fn print(&mut self, thread: ThreadRow, cx: &mut Context<Self>) {
        self.app_do(cx, move |app, cx| {
            let Some(account) = app.active_account() else { return };
            let id = thread.id.clone();
            app.run_bg(
                cx,
                move |b| b.open_thread(account, &id),
                move |app, result, cx| match result {
                    Ok(opened) => cx.emit(MailAppEvent::PrintThread { account_id: account, thread: opened.thread, messages: opened.messages }),
                    Err(e) => app.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx),
                },
            );
        });
    }

    fn open_move_to(&mut self, thread: ThreadRow, window: &mut Window, cx: &mut Context<Self>) {
        let labels = self.app.read(cx).labels().to_vec();
        let menu = cx.new(|cx| MoveToMenu::new(&thread, &labels, window, cx));
        self.open(
            menu,
            move |this, target: &gn_core::move_to::MoveTarget, _, cx| {
                let (id, tid, name) = (thread.id.clone(), target.id.clone(), target.name.resolve(&crate::i18n::translate));
                this.app_do(cx, move |app, cx| app.move_thread(&id, &tid, &name, cx));
            },
            window,
            cx,
        );
    }

    fn open_cheat_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.app.read(cx).settings().clone();
        let sheet = cx.new(|_| {
            CheatSheet::new(
                settings.shortcut_scheme,
                overrides_for(&settings),
                ShortcutPlatform::current(),
            )
        });
        self.open(sheet, |_, _: &(), _, _| {}, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{RouteCtx, engine_key, route_keystroke};
    use gn_core::settings::ShortcutScheme;
    use gn_core::shortcut_engine::{RouteResult, ShortcutPlatform, ShortcutUiState};
    use gn_core::shortcuts::ShortcutAction;
    use gpui_kit::{Keystroke, Modifiers};

    fn ks(key: &str, key_char: Option<&str>, shift: bool, ctrl: bool) -> Keystroke {
        Keystroke {
            modifiers: Modifiers { shift, control: ctrl, ..Default::default() },
            key: key.into(),
            key_char: key_char.map(str::to_string),
        }
    }

    fn ctx(scheme: ShortcutScheme, ui: ShortcutUiState) -> RouteCtx<'static> {
        RouteCtx { enabled: true, scheme, overrides: None, ui, in_input: false, platform: ShortcutPlatform::Windows, now: 1_000 }
    }

    fn open_thread() -> ShortcutUiState {
        ShortcutUiState { has_open_thread: true, can_archive: true, ..Default::default() }
    }

    #[test]
    fn printable_keys_use_the_produced_character() {
        assert_eq!(engine_key(&ks("3", Some("#"), true, false)), "#");
        assert_eq!(engine_key(&ks("i", Some("I"), true, false)), "I");
        assert_eq!(engine_key(&ks("slash", Some("/"), false, false)), "/");
        // Ctrl chords carry no typed character; shift upper-cases the letter.
        assert_eq!(engine_key(&ks("v", None, true, true)), "V");
        assert_eq!(engine_key(&ks("n", None, false, true)), "n");
        assert_eq!(engine_key(&ks("escape", None, false, false)), "Escape");
        assert_eq!(engine_key(&ks("down", None, false, false)), "ArrowDown");
        assert_eq!(engine_key(&ks("space", Some(" "), false, true)), " ");
        assert_eq!(engine_key(&ks("f9", None, false, false)), "F9");
    }

    #[test]
    fn single_keys_route_to_actions() {
        let c = ctx(ShortcutScheme::Gmail, open_thread());
        assert_eq!(route_keystroke(&ks("c", Some("c"), false, false), &c, None).action, Some(ShortcutAction::Compose));
        assert_eq!(route_keystroke(&ks("3", Some("#"), true, false), &c, None).action, Some(ShortcutAction::Trash));
        assert_eq!(route_keystroke(&ks("i", Some("I"), true, false), &c, None).action, Some(ShortcutAction::MarkRead));
        assert_eq!(route_keystroke(&ks("slash", Some("?"), true, false), &c, None).action, Some(ShortcutAction::OpenCheatSheet));
    }

    #[test]
    fn go_to_sequences_complete_and_expire() {
        let c = ctx(ShortcutScheme::Gmail, ShortcutUiState::default());
        let first = route_keystroke(&ks("g", Some("g"), false, false), &c, None);
        assert!(first.action.is_none() && first.prevent_default && first.pending.is_some());
        let second = route_keystroke(&ks("i", Some("i"), false, false), &c, first.pending.as_ref());
        assert_eq!(second.action, Some(ShortcutAction::GotoInbox));
        let late = RouteCtx { now: 1_000 + gn_core::shortcut_engine::SEQUENCE_TIMEOUT_MS + 1, ..c };
        assert_eq!(route_keystroke(&ks("i", Some("i"), false, false), &late, first.pending.as_ref()).action, None);
    }

    #[test]
    fn inert_in_inputs_overlays_and_when_disabled() {
        let c = RouteCtx { in_input: true, ..ctx(ShortcutScheme::Gmail, open_thread()) };
        assert_eq!(route_keystroke(&ks("c", Some("c"), false, false), &c, None), RouteResult { action: None, pending: None, prevent_default: false });
        let c = ctx(ShortcutScheme::Gmail, ShortcutUiState { overlay_open: true, ..open_thread() });
        assert!(!route_keystroke(&ks("c", Some("c"), false, false), &c, None).prevent_default);
        let c = RouteCtx { enabled: false, ..ctx(ShortcutScheme::Gmail, open_thread()) };
        assert!(!route_keystroke(&ks("c", Some("c"), false, false), &c, None).prevent_default);
    }

    #[test]
    fn thread_actions_need_an_open_thread() {
        let c = ctx(ShortcutScheme::Gmail, ShortcutUiState::default());
        assert_eq!(route_keystroke(&ks("e", Some("e"), false, false), &c, None).action, None);
    }

    #[test]
    fn outlook_scheme_uses_ctrl_chords() {
        let c = ctx(ShortcutScheme::Outlook, open_thread());
        assert_eq!(route_keystroke(&ks("v", None, true, true), &c, None).action, Some(ShortcutAction::MoveTo));
        assert_eq!(route_keystroke(&ks("n", None, false, true), &c, None).action, Some(ShortcutAction::Compose));
        // The gmail scheme rejects every ctrl chord.
        let g = ctx(ShortcutScheme::Gmail, open_thread());
        assert_eq!(route_keystroke(&ks("n", None, false, true), &g, None).action, None);
    }
}
