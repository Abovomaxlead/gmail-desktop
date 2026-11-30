//! Pure keyboard-shortcut engine. Defines per-scheme (gmail/outlook) binding
//! tables and an interpreter that routes a key-press snapshot (with
//! sequence-prefix and reserved-chord handling) to a `ShortcutAction`. The same
//! tables drive runtime routing, the cheat-sheet overlay, and the shortcut
//! customization dialog (override/validate/conflict-check helpers). No UI
//! toolkit access or side effects: the app owns the actual key listener and the
//! handler wiring, and feeds this engine a [`ShortcutInput`].
//!
//! The tables are the single source of truth for (a) runtime routing, (b) the
//! cheat sheet, (c) the tests. Table order matters only for Escape:
//! `CloseThread` is listed before `ClearSearch`, so the first matching `when`
//! wins — that IS the Escape priority rule.

use std::sync::LazyLock;

use crate::settings::ShortcutScheme;
use crate::shortcuts::{KeyChord, SchemeOverrides, ShortcutAction, ShortcutKeys};
use crate::translate::Translate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShortcutUiState {
    /// A thread is currently open in the reader.
    pub has_open_thread: bool,
    /// The open thread's archive affordance is meaningful (the reader's chip is the inbox).
    pub can_archive: bool,
    /// The current view is a search with a live query (there's something to clear).
    pub has_search_query: bool,
    /// The composer is open. It's its own input context — the router stays fully inert.
    pub composer_open: bool,
    /// A modal overlay (cheat sheet, attachment preview, …) is open. The overlay
    /// owns its own keys — the router stays fully inert, like `composer_open`.
    pub overlay_open: bool,
    /// The current view is Settings. There's no thread list there, so
    /// next/prev-thread bindings must stay unclaimed — leaving them unclaimed
    /// (not routed-then-ignored) is what lets native arrow-key scrolling keep working.
    pub in_settings: bool,
    /// At least one thread row is selected in the list (bulk-action context).
    pub has_selection: bool,
    /// An outbox entry is still inside its undo-send window ("z" has a target).
    pub can_undo: bool,
}

/// Cheat-sheet grouping (Compose / Navigation / Actions / Selection).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BindingGroup {
    Compose,
    Navigation,
    Actions,
    Selection,
}

/// Fixed cheat-sheet group order.
pub const GROUP_ORDER: [BindingGroup; 4] =
    [BindingGroup::Compose, BindingGroup::Navigation, BindingGroup::Actions, BindingGroup::Selection];

impl BindingGroup {
    /// i18n key of the group's heading.
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Compose => "shortcuts.group.compose",
            Self::Navigation => "shortcuts.group.navigation",
            Self::Actions => "shortcuts.group.actions",
            Self::Selection => "shortcuts.group.selection",
        }
    }
}

/// Guard deciding whether a binding currently applies.
pub type Guard = fn(&ShortcutUiState) -> bool;

#[derive(Debug, Clone)]
pub struct Binding {
    /// A single chord, or a two-key sequence `[prefix, then]`.
    pub keys: ShortcutKeys,
    pub action: ShortcutAction,
    pub when: Option<Guard>,
    /// i18n key naming the action in the cheat sheet.
    pub desc_key: &'static str,
    pub group: BindingGroup,
}

impl Binding {
    pub fn new(keys: ShortcutKeys, action: ShortcutAction, when: Option<Guard>, group: BindingGroup) -> Self {
        Self { keys, action, when, desc_key: action_desc_key(action), group }
    }
}

/// i18n key naming an action in the cheat sheet and the customization dialog.
pub fn action_desc_key(action: ShortcutAction) -> &'static str {
    use ShortcutAction::*;
    match action {
        Compose => "shortcuts.action.compose",
        FocusSearch => "shortcuts.action.focusSearch",
        NextThread => "shortcuts.action.nextThread",
        PrevThread => "shortcuts.action.prevThread",
        Archive => "shortcuts.action.archive",
        Trash => "shortcuts.action.trash",
        Reply => "shortcuts.action.reply",
        ToggleStar => "shortcuts.action.toggleStar",
        CloseThread => "shortcuts.action.closeThread",
        ClearSearch => "shortcuts.action.clearSearch",
        OpenCheatSheet => "shortcuts.action.openCheatSheet",
        ReplyAll => "shortcuts.action.replyAll",
        Forward => "shortcuts.action.forward",
        GotoInbox => "shortcuts.action.gotoInbox",
        GotoStarred => "shortcuts.action.gotoStarred",
        GotoSnoozed => "shortcuts.action.gotoSnoozed",
        GotoSent => "shortcuts.action.gotoSent",
        GotoDrafts => "shortcuts.action.gotoDrafts",
        GotoAll => "shortcuts.action.gotoAll",
        SelectThread => "shortcuts.action.selectThread",
        SelectAll => "shortcuts.action.selectAll",
        SelectNone => "shortcuts.action.selectNone",
        SelectRead => "shortcuts.action.selectRead",
        SelectUnread => "shortcuts.action.selectUnread",
        MarkRead => "shortcuts.action.markRead",
        MarkUnread => "shortcuts.action.markUnread",
        Snooze => "shortcuts.action.snooze",
        Undo => "shortcuts.action.undo",
        OpenLabels => "shortcuts.action.openLabels",
        ArchiveAndPrev => "shortcuts.action.archiveAndPrev",
        ArchiveAndNext => "shortcuts.action.archiveAndNext",
        ReportSpam => "shortcuts.action.reportSpam",
        Mute => "shortcuts.action.mute",
        MarkImportant => "shortcuts.action.markImportant",
        MarkNotImportant => "shortcuts.action.markNotImportant",
        DeleteForever => "shortcuts.action.deleteForever",
        MoveTo => "shortcuts.action.moveTo",
        Print => "shortcuts.action.print",
        SyncNow => "shortcuts.action.syncNow",
    }
}

/// A live two-key sequence: the prefix chord plus the `now` it was pressed at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPrefix {
    pub prefix: KeyChord,
    pub at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShortcutPlatform {
    Linux,
    Mac,
    #[default]
    Windows,
}

impl ShortcutPlatform {
    /// Maps a platform string (`navigator.platform`-style): anything with "mac"
    /// is macOS, "linux" is Linux, everything else (incl. unknown) is Windows.
    pub fn detect(nav_platform: &str) -> Self {
        let p = nav_platform.to_ascii_lowercase();
        if p.contains("mac") {
            Self::Mac
        } else if p.contains("linux") {
            Self::Linux
        } else {
            Self::Windows
        }
    }

    /// The platform this binary was compiled for.
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

/// `detectPlatform` of the TS engine.
pub fn detect_platform(nav_platform: &str) -> ShortcutPlatform {
    ShortcutPlatform::detect(nav_platform)
}

/// One key press plus the context needed to route it.
#[derive(Debug, Clone)]
pub struct ShortcutInput<'a> {
    /// The produced key name/character (`"c"`, `"Escape"`, `"ArrowDown"`, `"#"`).
    pub key: &'a str,
    pub shift_key: bool,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub alt_key: bool,
    /// Focus is in a text input (or any editable control).
    pub in_input: bool,
    /// The persisted `shortcuts` setting.
    pub shortcuts_enabled: bool,
    /// The active scheme (the persisted `shortcutScheme` setting).
    pub scheme: ShortcutScheme,
    /// For the reserved-chord guard: Ctrl/Cmd+Q shadows app quit off Windows.
    pub platform: ShortcutPlatform,
    /// Injected clock (epoch ms) — keeps sequence timeouts pure.
    pub now: i64,
    /// The active scheme's user overrides (rebinds / disables).
    pub overrides: Option<&'a SchemeOverrides>,
    pub ui_state: ShortcutUiState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteResult {
    pub action: Option<ShortcutAction>,
    /// The pending prefix to carry into the next key press.
    pub pending: Option<PendingPrefix>,
    /// True when the router claimed the key — the caller must swallow the event.
    pub prevent_default: bool,
}

impl RouteResult {
    fn none() -> Self {
        Self { action: None, pending: None, prevent_default: false }
    }

    fn fire(action: ShortcutAction) -> Self {
        Self { action: Some(action), pending: None, prevent_default: true }
    }
}

// --- binding tables ---------------------------------------------------------

fn chord(key: &str, shift: Option<bool>, ctrl: Option<bool>) -> KeyChord {
    KeyChord { key: key.to_string(), shift, ctrl }
}

/// A plain key.
fn k(key: &str) -> KeyChord {
    chord(key, None, None)
}

/// Ctrl (or Cmd) + key.
fn c(key: &str) -> KeyChord {
    chord(key, None, Some(true))
}

/// Shift + key (the produced character is uppercase / shifted).
fn s(key: &str) -> KeyChord {
    chord(key, Some(true), None)
}

/// Ctrl + Shift + key.
fn cs(key: &str) -> KeyChord {
    chord(key, Some(true), Some(true))
}

fn one(c: KeyChord) -> ShortcutKeys {
    ShortcutKeys::Single(c)
}

fn seq(a: KeyChord, b: KeyChord) -> ShortcutKeys {
    ShortcutKeys::Sequence([a, b])
}

fn open(ui: &ShortcutUiState) -> bool {
    ui.has_open_thread
}
fn open_archivable(ui: &ShortcutUiState) -> bool {
    ui.has_open_thread && ui.can_archive
}
fn open_in_list(ui: &ShortcutUiState) -> bool {
    ui.has_open_thread && !ui.in_settings
}
fn in_list(ui: &ShortcutUiState) -> bool {
    !ui.in_settings
}
fn has_search(ui: &ShortcutUiState) -> bool {
    ui.has_search_query
}
fn selection_or_open(ui: &ShortcutUiState) -> bool {
    ui.has_selection || ui.has_open_thread
}
fn can_undo(ui: &ShortcutUiState) -> bool {
    ui.can_undo
}

fn gmail_table() -> Vec<Binding> {
    use BindingGroup::{Actions, Navigation, Selection};
    use ShortcutAction::*;
    let b = Binding::new;
    vec![
        b(one(k("Escape")), CloseThread, Some(open), Navigation),
        b(one(k("Escape")), ClearSearch, Some(has_search), Navigation),
        b(one(k("c")), ShortcutAction::Compose, None, BindingGroup::Compose),
        b(one(k("/")), FocusSearch, None, Navigation),
        b(one(k("j")), NextThread, Some(in_list), Navigation),
        b(one(k("k")), PrevThread, Some(open_in_list), Navigation),
        b(one(k("e")), Archive, Some(open_archivable), Actions),
        b(one(k("#")), Trash, Some(open), Actions),
        b(one(k("r")), Reply, Some(open), Actions),
        b(one(k("s")), ToggleStar, Some(open), Actions),
        b(one(k("?")), OpenCheatSheet, None, Actions),
        b(one(k("F1")), OpenCheatSheet, None, Actions),
        b(one(k("a")), ReplyAll, Some(open), Actions),
        b(one(k("f")), Forward, Some(open), Actions),
        // Go-to-folder sequences. Gmail's "all mail" (g then a) maps to the
        // app's Archive view — the sidebar's ARCHIVE view replaces All Mail here.
        b(seq(k("g"), k("i")), GotoInbox, None, Navigation),
        b(seq(k("g"), k("s")), GotoStarred, None, Navigation),
        b(seq(k("g"), k("b")), GotoSnoozed, None, Navigation),
        b(seq(k("g"), k("t")), GotoSent, None, Navigation),
        b(seq(k("g"), k("d")), GotoDrafts, None, Navigation),
        b(seq(k("g"), k("a")), GotoAll, None, Navigation),
        b(one(k("x")), SelectThread, Some(open_in_list), Selection),
        b(seq(k("*"), k("a")), SelectAll, Some(in_list), Selection),
        b(seq(k("*"), k("n")), SelectNone, Some(in_list), Selection),
        b(seq(k("*"), k("r")), SelectRead, Some(in_list), Selection),
        b(seq(k("*"), k("u")), SelectUnread, Some(in_list), Selection),
        b(one(s("I")), MarkRead, Some(selection_or_open), Actions),
        b(one(s("U")), MarkUnread, Some(open), Actions),
        b(one(k("b")), Snooze, Some(open), Actions),
        b(one(k("z")), Undo, Some(can_undo), Actions),
        b(one(k("l")), OpenLabels, Some(open), Actions),
        b(one(k("[")), ArchiveAndPrev, Some(open_archivable), Actions),
        b(one(k("]")), ArchiveAndNext, Some(open_archivable), Actions),
        // Wave 3. '!' and '+' match the PRODUCED character, so shift stays
        // undeclared (same layout-independence rule as '#'); '=' doubles for
        // important because Gmail itself binds both = and +.
        b(one(k("!")), ReportSpam, Some(open), Actions),
        b(one(k("m")), Mute, Some(open), Actions),
        b(one(k("+")), MarkImportant, Some(open), Actions),
        b(one(k("=")), MarkImportant, Some(open), Actions),
        b(one(k("-")), MarkNotImportant, Some(open), Actions),
        b(one(k("v")), MoveTo, Some(open), Actions),
    ]
}

fn outlook_table() -> Vec<Binding> {
    use BindingGroup::{Actions, Navigation, Selection};
    use ShortcutAction::*;
    let b = Binding::new;
    vec![
        b(one(k("Escape")), CloseThread, Some(open), Navigation),
        b(one(k("Escape")), ClearSearch, Some(has_search), Navigation),
        b(one(c("n")), ShortcutAction::Compose, None, BindingGroup::Compose),
        b(one(c("e")), FocusSearch, None, Navigation),
        b(one(k("ArrowDown")), NextThread, Some(in_list), Navigation),
        b(one(k("ArrowUp")), PrevThread, Some(open_in_list), Navigation),
        b(one(k("Backspace")), Archive, Some(open_archivable), Actions),
        // Wave-3 review constraint: matching is shift-agnostic when a chord
        // leaves `shift` undeclared and the first match wins — so plain Delete
        // MUST pin `shift: false`, and Shift+Delete is ALSO ordered first
        // (belt and braces).
        b(one(s("Delete")), DeleteForever, Some(open), Actions),
        b(one(chord("Delete", Some(false), None)), Trash, Some(open), Actions),
        b(one(c("d")), Trash, Some(open), Actions),
        b(one(c("r")), Reply, Some(open), Actions),
        b(one(cs("R")), ReplyAll, Some(open), Actions),
        b(one(c("f")), Forward, Some(open), Actions),
        b(one(k("Insert")), ToggleStar, Some(open), Actions),
        b(one(k("?")), OpenCheatSheet, None, Actions),
        b(one(k("F1")), OpenCheatSheet, None, Actions),
        // Classic Outlook's Ctrl+Y "go to folder" dialog, flattened into a
        // sequence over the same letters as the gmail scheme. Ctrl+Shift+I is
        // the direct inbox jump; both share a descKey so the cheat sheet merges
        // them.
        b(seq(c("y"), k("i")), GotoInbox, None, Navigation),
        b(seq(c("y"), k("s")), GotoStarred, None, Navigation),
        b(seq(c("y"), k("b")), GotoSnoozed, None, Navigation),
        b(seq(c("y"), k("t")), GotoSent, None, Navigation),
        b(seq(c("y"), k("d")), GotoDrafts, None, Navigation),
        b(seq(c("y"), k("a")), GotoAll, None, Navigation),
        b(one(cs("I")), GotoInbox, None, Navigation),
        b(one(k("F3")), FocusSearch, None, Navigation),
        b(one(c(" ")), SelectThread, Some(open_in_list), Selection),
        b(one(c("a")), SelectAll, Some(in_list), Selection),
        b(one(c("q")), MarkRead, Some(selection_or_open), Actions),
        b(one(c("u")), MarkUnread, Some(open), Actions),
        b(one(c("z")), Undo, Some(can_undo), Actions),
        // Wave 3. Ctrl+Shift+<letter> produces the UPPERCASE character, so the
        // chord declares 'V' + shift:true — the pair a real keystroke emits.
        b(one(cs("V")), MoveTo, Some(open), Actions),
        b(one(c("p")), Print, Some(open), Actions),
        b(one(k("F9")), SyncNow, None, Actions),
    ]
}

static GMAIL_BINDINGS: LazyLock<Vec<Binding>> = LazyLock::new(gmail_table);
static OUTLOOK_BINDINGS: LazyLock<Vec<Binding>> = LazyLock::new(outlook_table);

/// The default Gmail-style bindings.
pub fn gmail_bindings() -> &'static [Binding] {
    &GMAIL_BINDINGS
}

/// The classic-Outlook vocabulary for the same actions. Ctrl means Ctrl/Cmd.
pub fn outlook_bindings() -> &'static [Binding] {
    &OUTLOOK_BINDINGS
}

pub fn bindings_for_scheme(scheme: ShortcutScheme) -> &'static [Binding] {
    match scheme {
        ShortcutScheme::Outlook => outlook_bindings(),
        ShortcutScheme::Gmail => gmail_bindings(),
    }
}

/// Merge a scheme's user overrides onto its default binding table (the
/// one-action-one-binding model). For each action with an override: `keys:
/// None` drops all its bindings (disabled); a chord/sequence replaces the
/// action with ONE binding — emitted at the position of its first default
/// binding, carrying that binding's desc_key/group/guard — and its other
/// default bindings are dropped (collapse-to-one). Actions without an override
/// pass through unchanged; an override for an action absent from this scheme is
/// ignored. Table order is otherwise preserved, so Escape priority and
/// reserved-chord filtering downstream keep working.
pub fn apply_overrides(bindings: &[Binding], overrides: &SchemeOverrides) -> Vec<Binding> {
    let mut result = Vec::with_capacity(bindings.len());
    let mut emitted: Vec<ShortcutAction> = Vec::new();
    for b in bindings {
        let Some(ov) = overrides.get(&b.action) else {
            result.push(b.clone());
            continue;
        };
        let Some(keys) = &ov.keys else { continue }; // disabled — drop every binding of this action
        if emitted.contains(&b.action) {
            continue; // collapse — only the first position emits
        }
        emitted.push(b.action);
        result.push(Binding { keys: keys.clone(), ..b.clone() });
    }
    result
}

// --- routing ----------------------------------------------------------------

/// A sequence prefix expires this many ms after it was pressed.
pub const SEQUENCE_TIMEOUT_MS: i64 = 1500;

/// Keydowns of the modifier keys themselves; they must not cancel a pending
/// sequence (the user may be mid-chord) and never route.
fn is_modifier_key(key: &str) -> bool {
    matches!(key, "Control" | "Meta" | "Alt" | "Shift")
}

fn same_chord(a: &KeyChord, b: &KeyChord) -> bool {
    a.key == b.key && a.shift.unwrap_or(false) == b.shift.unwrap_or(false) && a.ctrl.unwrap_or(false) == b.ctrl.unwrap_or(false)
}

fn chord_matches(chord: &KeyChord, input: &ShortcutInput) -> bool {
    if input.key != chord.key {
        return false;
    }
    if (input.ctrl_key || input.meta_key) != chord.ctrl.unwrap_or(false) {
        return false;
    }
    if input.alt_key {
        return false;
    }
    if let Some(shift) = chord.shift
        && input.shift_key != shift
    {
        return false;
    }
    true
}

/// Chords the app must never claim: Ctrl+W (close window) everywhere, and
/// Ctrl/Cmd+Q wherever the platform routes it to app quit (linux, mac).
/// DevTools-style chords and Ctrl+C/V/X/A/Z need no entry — the router only
/// claims what a table lists (outlook) or no chords at all (gmail), and
/// `in_input` is already fully inert, so those always fall through untouched.
pub fn is_reserved_chord(chord: &KeyChord, platform: ShortcutPlatform) -> bool {
    if chord.ctrl != Some(true) {
        return false;
    }
    chord.key == "w" || (chord.key == "q" && platform != ShortcutPlatform::Windows)
}

/// Routes one key press against a binding table.
///
/// Suppression rules:
/// - `shortcuts_enabled == false` → inert for everything.
/// - `composer_open` → inert for everything, including Escape.
/// - `overlay_open` → inert for everything, including Escape (the overlay owns
///   Escape via its own handler).
/// - `in_input` → inert for everything, including Escape.
///   (All four also drop any pending sequence prefix.)
/// - Chord policy is per-scheme: gmail rejects every ctrl/meta chord; outlook
///   claims only chords its table lists; alt chords are never claimed.
///
/// Exported separately from [`route_shortcut`] so engine tests can drive
/// synthetic binding tables.
pub fn route_with_bindings(bindings: &[Binding], input: &ShortcutInput, pending: Option<&PendingPrefix>) -> RouteResult {
    if !input.shortcuts_enabled || input.ui_state.composer_open || input.ui_state.overlay_open || input.in_input {
        return RouteResult::none();
    }
    if is_modifier_key(input.key) {
        return RouteResult { action: None, pending: pending.cloned(), prevent_default: false };
    }

    // Chord policy (the scheme-defining difference): alt chords are never
    // claimed by any scheme; the gmail scheme rejects every ctrl/meta chord;
    // the outlook scheme claims only chords its table lists — everything else
    // falls through unclaimed.
    if input.alt_key {
        return RouteResult::none();
    }
    if input.scheme == ShortcutScheme::Gmail && (input.ctrl_key || input.meta_key) {
        return RouteResult::none();
    }

    // 1. A live (unexpired) prefix: try to complete a sequence. A non-matching
    //    key cancels the prefix and falls through to fresh routing below —
    //    stale prefixes can never fire minutes later.
    if let Some(p) = pending
        && input.now - p.at <= SEQUENCE_TIMEOUT_MS
    {
        for b in bindings {
            let ShortcutKeys::Sequence([first, second]) = &b.keys else { continue };
            if !same_chord(first, &p.prefix)
                || is_reserved_chord(second, input.platform)
                || !chord_matches(second, input)
                || b.when.is_some_and(|w| !w(&input.ui_state))
            {
                continue;
            }
            return RouteResult::fire(b.action);
        }
    }

    // 2. Fresh keystroke: only keys that appear as a sequence prefix in the
    //    active table start a sequence (claimed). Prefix keys never double as singles.
    for b in bindings {
        let ShortcutKeys::Sequence([first, _]) = &b.keys else { continue };
        if is_reserved_chord(first, input.platform) || !chord_matches(first, input) {
            continue;
        }
        return RouteResult {
            action: None,
            pending: Some(PendingPrefix { prefix: first.clone(), at: input.now }),
            prevent_default: true,
        };
    }

    // 3. Single-chord bindings: first match with a passing guard wins (this
    //    table order IS the Escape closeThread > clearSearch priority).
    for b in bindings {
        let ShortcutKeys::Single(single) = &b.keys else { continue };
        if is_reserved_chord(single, input.platform)
            || !chord_matches(single, input)
            || b.when.is_some_and(|w| !w(&input.ui_state))
        {
            continue;
        }
        return RouteResult::fire(b.action);
    }
    RouteResult::none()
}

/// Routes against the active scheme's table with user overrides applied.
pub fn route_shortcut(input: &ShortcutInput, pending: Option<&PendingPrefix>) -> RouteResult {
    let effective = match input.overrides {
        Some(ov) if !ov.is_empty() => apply_overrides(bindings_for_scheme(input.scheme), ov),
        _ => bindings_for_scheme(input.scheme).to_vec(),
    };
    route_with_bindings(&effective, input, pending)
}

// --- cheat-sheet presentation -----------------------------------------------

fn key_label(key: &str) -> String {
    match key {
        "Escape" => "Esc".to_string(),
        "ArrowUp" => "↑".to_string(),
        "ArrowDown" => "↓".to_string(),
        " " => "Space".to_string(),
        k if k.chars().count() == 1 => k.to_uppercase(),
        k => k.to_string(),
    }
}

fn chord_label(chord: &KeyChord, platform: ShortcutPlatform) -> String {
    let base = key_label(&chord.key);
    let shift = if chord.shift == Some(true) { "Shift+" } else { "" };
    let mod_ = if chord.ctrl == Some(true) {
        if platform == ShortcutPlatform::Mac { "⌘" } else { "Ctrl+" }
    } else {
        ""
    };
    // macOS convention orders shift before the command key (Shift+⌘R); on
    // windows/linux Ctrl comes first (Ctrl+Shift+R).
    if platform == ShortcutPlatform::Mac { format!("{shift}{mod_}{base}") } else { format!("{mod_}{shift}{base}") }
}

/// Human-readable key label(s) for a binding: `Ctrl+N`, `Esc`, `G then I`.
pub fn format_keys(keys: &ShortcutKeys, platform: ShortcutPlatform, t: Translate) -> String {
    match keys {
        ShortcutKeys::Sequence([a, b]) => {
            t("shortcuts.then", &[("first", &chord_label(a, platform)), ("second", &chord_label(b, platform))])
        }
        ShortcutKeys::Single(c) => chord_label(c, platform),
    }
}

fn chords_of(keys: &ShortcutKeys) -> &[KeyChord] {
    match keys {
        ShortcutKeys::Single(c) => std::slice::from_ref(c),
        ShortcutKeys::Sequence(pair) => pair,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheatSheetRow {
    pub desc_key: &'static str,
    /// Already-formatted key label(s); alternatives joined with " / ".
    pub keys: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheatSheetGroup {
    pub group: BindingGroup,
    pub label_key: &'static str,
    pub rows: Vec<CheatSheetRow>,
}

/// Turns a binding table into grouped, localised cheat-sheet data. Groups keep a
/// fixed order and vanish when empty; bindings sharing a `desc_key` (e.g.
/// outlook's Delete and Ctrl+D → trash) merge into one row.
pub fn cheat_sheet_groups(bindings: &[Binding], platform: ShortcutPlatform, t: Translate) -> Vec<CheatSheetGroup> {
    let mut groups = Vec::new();
    for group in GROUP_ORDER {
        let mut rows: Vec<CheatSheetRow> = Vec::new();
        for b in bindings.iter().filter(|b| b.group == group) {
            // A binding whose chord is reserved on this platform can never fire
            // there (e.g. Ctrl+Q off windows) — showing it would advertise a key
            // that quits the app instead.
            if chords_of(&b.keys).iter().any(|c| is_reserved_chord(c, platform)) {
                continue;
            }
            let formatted = format_keys(&b.keys, platform, t);
            match rows.iter_mut().find(|r| r.desc_key == b.desc_key) {
                Some(existing) => {
                    existing.keys.push_str(" / ");
                    existing.keys.push_str(&formatted);
                }
                None => rows.push(CheatSheetRow { desc_key: b.desc_key, keys: formatted }),
            }
        }
        if !rows.is_empty() {
            groups.push(CheatSheetGroup { group, label_key: group.label_key(), rows });
        }
    }
    groups
}

// --- customization ----------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct ChordEvent<'a> {
    pub key: &'a str,
    pub shift_key: bool,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub alt_key: bool,
}

/// Build the stored chord from a key-press snapshot. `ctrl` ≡ Ctrl-or-Meta;
/// `shift` is recorded only when held. Alt is intentionally dropped (never a chord).
pub fn chord_from_event(e: &ChordEvent) -> KeyChord {
    KeyChord {
        key: e.key.to_string(),
        shift: e.shift_key.then_some(true),
        ctrl: (e.ctrl_key || e.meta_key).then_some(true),
    }
}

/// Reject chords the router would never fire, so the editor can't persist a
/// dead key: modifier-only presses, alt chords (never claimed), reserved chords
/// (Ctrl+W always; Ctrl/Cmd+Q off Windows), and — in the gmail scheme only —
/// any ctrl/meta chord (scheme policy). The error is an i18n key.
pub fn validate_chord(e: &ChordEvent, scheme: ShortcutScheme, platform: ShortcutPlatform) -> Result<(), &'static str> {
    if is_modifier_key(e.key) {
        return Err("shortcutEditor.invalid.modifierOnly");
    }
    if e.alt_key {
        return Err("shortcutEditor.invalid.alt");
    }
    let chord = chord_from_event(e);
    if is_reserved_chord(&chord, platform) {
        return Err("shortcutEditor.invalid.reserved");
    }
    if scheme == ShortcutScheme::Gmail && chord.ctrl == Some(true) {
        return Err("shortcutEditor.invalid.gmailChord");
    }
    Ok(())
}

fn keys_equal(a: &ShortcutKeys, b: &ShortcutKeys) -> bool {
    match (a, b) {
        (ShortcutKeys::Single(x), ShortcutKeys::Single(y)) => same_chord(x, y),
        (ShortcutKeys::Sequence([a0, a1]), ShortcutKeys::Sequence([b0, b1])) => same_chord(a0, b0) && same_chord(a1, b1),
        _ => false,
    }
}

/// True when `keys` would overlap a two-key sequence such that the router (which
/// matches sequence prefixes before single chords) silently never fires one of
/// the two bindings: a single chord equal to some binding's sequence-prefix
/// chord, or a sequence whose first chord equals some single binding's chord.
/// Two sequences that merely share a prefix are fine and not flagged. Ignores
/// `except_action`.
pub fn has_prefix_collision(effective: &[Binding], keys: &ShortcutKeys, except_action: ShortcutAction) -> bool {
    effective.iter().filter(|b| b.action != except_action).any(|b| match (keys, &b.keys) {
        (ShortcutKeys::Single(cand), ShortcutKeys::Sequence([prefix, _])) => same_chord(prefix, cand),
        (ShortcutKeys::Sequence([first, _]), ShortcutKeys::Single(single)) => same_chord(single, first),
        _ => false,
    })
}

/// Distinct other actions in the effective table bound to `keys` (single vs
/// single, or sequence vs sequence). Ignores `except_action`. Disabled actions
/// are already absent from `effective`, so they never conflict.
pub fn find_conflicts(effective: &[Binding], keys: &ShortcutKeys, except_action: ShortcutAction) -> Vec<ShortcutAction> {
    let mut out = Vec::new();
    for b in effective {
        if b.action != except_action && keys_equal(&b.keys, keys) && !out.contains(&b.action) {
            out.push(b.action);
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditableRow {
    pub action: ShortcutAction,
    pub desc_key: &'static str,
    /// Formatted key label; empty when disabled.
    pub keys: String,
    pub disabled: bool,
    /// The action has any override entry (drives the per-row Reset affordance).
    pub overridden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditableGroup {
    pub group: BindingGroup,
    pub label_key: &'static str,
    pub rows: Vec<EditableRow>,
}

/// One editable row per action of the active scheme, grouped in fixed order.
/// Built from the DEFAULT table (not `apply_overrides` output) so a disabled
/// action still appears and can be re-enabled. For a non-overridden action the
/// row shows its first default binding's key; a rebind shows the override key;
/// a disable shows an empty key with `disabled`.
pub fn editable_shortcut_rows(
    scheme: ShortcutScheme,
    overrides: &SchemeOverrides,
    platform: ShortcutPlatform,
    t: Translate,
) -> Vec<EditableGroup> {
    let defaults = bindings_for_scheme(scheme);
    let mut groups = Vec::new();
    for group in GROUP_ORDER {
        let mut rows: Vec<EditableRow> = Vec::new();
        for b in defaults.iter().filter(|b| b.group == group) {
            if rows.iter().any(|r| r.action == b.action) {
                continue;
            }
            let row = match overrides.get(&b.action) {
                None => EditableRow {
                    action: b.action,
                    desc_key: b.desc_key,
                    keys: format_keys(&b.keys, platform, t),
                    disabled: false,
                    overridden: false,
                },
                Some(ov) => match &ov.keys {
                    None => EditableRow { action: b.action, desc_key: b.desc_key, keys: String::new(), disabled: true, overridden: true },
                    Some(keys) => EditableRow {
                        action: b.action,
                        desc_key: b.desc_key,
                        keys: format_keys(keys, platform, t),
                        disabled: false,
                        overridden: true,
                    },
                },
            };
            rows.push(row);
        }
        if !rows.is_empty() {
            groups.push(EditableGroup { group, label_key: group.label_key(), rows });
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shortcuts::ShortcutOverride;
    use crate::translate::test_en::t;
    use ShortcutAction as A;

    fn base() -> ShortcutUiState {
        ShortcutUiState::default()
    }
    fn open_ui() -> ShortcutUiState {
        ShortcutUiState { has_open_thread: true, can_archive: true, ..base() }
    }

    /// A gmail/linux key press at t=1000 with nothing open.
    fn inp(key: &str) -> ShortcutInput<'_> {
        ShortcutInput {
            key,
            shift_key: false,
            ctrl_key: false,
            meta_key: false,
            alt_key: false,
            in_input: false,
            shortcuts_enabled: true,
            scheme: ShortcutScheme::Gmail,
            platform: ShortcutPlatform::Linux,
            now: 1_000,
            overrides: None,
            ui_state: base(),
        }
    }

    fn outlook(key: &str) -> ShortcutInput<'_> {
        ShortcutInput { scheme: ShortcutScheme::Outlook, ..inp(key) }
    }

    fn with_ui(key: &str, ui: ShortcutUiState) -> ShortcutInput<'_> {
        ShortcutInput { ui_state: ui, ..inp(key) }
    }

    fn route(i: ShortcutInput) -> Option<ShortcutAction> {
        route_shortcut(&i, None).action
    }

    fn unclaimed() -> RouteResult {
        RouteResult { action: None, pending: None, prevent_default: false }
    }

    fn claimed(action: ShortcutAction) -> RouteResult {
        RouteResult { action: Some(action), pending: None, prevent_default: true }
    }

    fn pending(key: &str, at: i64) -> PendingPrefix {
        PendingPrefix { prefix: k(key), at }
    }

    // --- gmail basic routing ---

    #[test]
    fn simple_keys_route_to_their_actions() {
        assert_eq!(route(inp("c")), Some(A::Compose));
        assert_eq!(route(inp("/")), Some(A::FocusSearch));
        assert_eq!(route(inp("j")), Some(A::NextThread));
        assert_eq!(route(with_ui("j", open_ui())), Some(A::NextThread));
    }

    #[test]
    fn k_needs_an_open_thread() {
        assert_eq!(route(inp("k")), None);
        assert_eq!(route(with_ui("k", open_ui())), Some(A::PrevThread));
    }

    #[test]
    fn e_archives_only_when_open_and_archivable() {
        assert_eq!(route(with_ui("e", open_ui())), Some(A::Archive));
        assert_eq!(route(with_ui("e", ShortcutUiState { has_open_thread: true, ..base() })), None);
        assert_eq!(route(with_ui("e", ShortcutUiState { can_archive: true, ..base() })), None);
    }

    #[test]
    fn trash_reply_star_need_an_open_thread() {
        let open = ShortcutUiState { has_open_thread: true, ..base() };
        for (key, action) in [("#", A::Trash), ("r", A::Reply), ("s", A::ToggleStar)] {
            assert_eq!(route(ShortcutInput { shift_key: key == "#", ..with_ui(key, open) }), Some(action));
            assert_eq!(route(ShortcutInput { shift_key: key == "#", ..inp(key) }), None);
        }
    }

    #[test]
    fn escape_closes_the_open_thread_before_clearing_a_search() {
        let both = ShortcutUiState { has_open_thread: true, has_search_query: true, ..base() };
        assert_eq!(route(with_ui("Escape", both)), Some(A::CloseThread));
        assert_eq!(route(with_ui("Escape", ShortcutUiState { has_search_query: true, ..base() })), Some(A::ClearSearch));
        assert_eq!(route(inp("Escape")), None);
    }

    #[test]
    fn unknown_keys_route_to_null() {
        for key in ["F5", "1", "y"] {
            assert_eq!(route(inp(key)), None, "{key}");
        }
    }

    #[test]
    fn three_without_shift_does_not_trash_and_uppercase_does_not_match_lowercase() {
        assert_eq!(route(with_ui("3", ShortcutUiState { has_open_thread: true, ..base() })), None);
        assert_eq!(route(ShortcutInput { shift_key: true, ..inp("C") }), None);
    }

    // --- suppression ---

    #[test]
    fn in_input_suppresses_everything_including_escape() {
        let ui = ShortcutUiState { has_open_thread: true, can_archive: true, has_search_query: true, ..base() };
        for key in ["c", "/", "j", "k", "e", "#", "r", "s", "Escape"] {
            assert_eq!(route(ShortcutInput { in_input: true, ..with_ui(key, ui) }), None, "{key}");
        }
    }

    #[test]
    fn composer_overlay_and_disabled_suppress_everything() {
        let ui = ShortcutUiState { has_open_thread: true, can_archive: true, has_search_query: true, ..base() };
        for key in ["c", "/", "j", "k", "e", "#", "r", "s", "Escape"] {
            assert_eq!(route(with_ui(key, ShortcutUiState { composer_open: true, ..ui })), None, "composer {key}");
            assert_eq!(route(with_ui(key, ShortcutUiState { overlay_open: true, ..ui })), None, "overlay {key}");
            assert_eq!(route(ShortcutInput { shortcuts_enabled: false, ..with_ui(key, ui) }), None, "disabled {key}");
        }
    }

    #[test]
    fn overlay_suppression_claims_nothing() {
        assert_eq!(route_shortcut(&with_ui("c", ShortcutUiState { overlay_open: true, ..base() }), None), unclaimed());
    }

    #[test]
    fn j_and_k_fall_through_unclaimed_in_settings() {
        assert_eq!(route_shortcut(&with_ui("j", ShortcutUiState { in_settings: true, ..base() }), None), unclaimed());
        let ui = ShortcutUiState { has_open_thread: true, in_settings: true, ..base() };
        assert_eq!(route_shortcut(&with_ui("k", ui), None), unclaimed());
        assert_eq!(route(with_ui("j", base())), Some(A::NextThread));
    }

    #[test]
    fn gmail_chords_are_never_claimed() {
        let ui = ShortcutUiState { has_open_thread: true, can_archive: true, has_search_query: true, ..base() };
        for i in [
            ShortcutInput { ctrl_key: true, ..with_ui("c", ui) },
            ShortcutInput { meta_key: true, ..with_ui("c", ui) },
            ShortcutInput { alt_key: true, ..with_ui("c", ui) },
            ShortcutInput { ctrl_key: true, ..with_ui("r", ui) },
            ShortcutInput { meta_key: true, ..with_ui("Escape", ui) },
            ShortcutInput { ctrl_key: true, shift_key: true, ..with_ui("#", ui) },
        ] {
            assert_eq!(route_shortcut(&i, None), unclaimed());
        }
    }

    #[test]
    fn shift_alone_is_not_a_chord() {
        let i = ShortcutInput { shift_key: true, ..with_ui("#", ShortcutUiState { has_open_thread: true, ..base() }) };
        assert_eq!(route(i), Some(A::Trash));
    }

    #[test]
    fn route_result_shapes() {
        assert_eq!(route_shortcut(&inp("c"), None), claimed(A::Compose));
        assert_eq!(route_shortcut(&inp("z"), None), unclaimed());
    }

    #[test]
    fn detect_platform_maps_navigator_strings() {
        assert_eq!(detect_platform("MacIntel"), ShortcutPlatform::Mac);
        assert_eq!(detect_platform("Linux x86_64"), ShortcutPlatform::Linux);
        assert_eq!(detect_platform("Win32"), ShortcutPlatform::Windows);
        assert_eq!(detect_platform("FreeBSD amd64"), ShortcutPlatform::Windows);
        assert_eq!(detect_platform(""), ShortcutPlatform::Windows);
        assert_eq!(detect_platform("Linux armv8l"), ShortcutPlatform::Linux);
        assert_eq!(detect_platform("MacPPC"), ShortcutPlatform::Mac);
    }

    #[test]
    fn cheat_sheet_keys_open_the_sheet_and_obey_suppression() {
        assert_eq!(route(ShortcutInput { shift_key: true, ..inp("?") }), Some(A::OpenCheatSheet));
        assert_eq!(route(inp("F1")), Some(A::OpenCheatSheet));
        assert_eq!(route(ShortcutInput { in_input: true, ..inp("?") }), None);
        assert_eq!(route(with_ui("F1", ShortcutUiState { composer_open: true, ..base() })), None);
        assert_eq!(route(ShortcutInput { shortcuts_enabled: false, ..inp("?") }), None);
        assert_eq!(route(ShortcutInput { shift_key: true, scheme: ShortcutScheme::Outlook, ..inp("?") }), Some(A::OpenCheatSheet));
    }

    #[test]
    fn reply_all_and_forward_need_an_open_thread() {
        assert_eq!(route(with_ui("a", open_ui())), Some(A::ReplyAll));
        assert_eq!(route(inp("a")), None);
        assert_eq!(route(with_ui("f", open_ui())), Some(A::Forward));
        assert_eq!(route(inp("f")), None);
    }

    // --- gmail sequences ---

    #[test]
    fn g_starts_a_goto_prefix_and_claims_the_key() {
        let r = route_shortcut(&ShortcutInput { now: 5_000, ..inp("g") }, None);
        assert_eq!(r, RouteResult { action: None, pending: Some(pending("g", 5_000)), prevent_default: true });
    }

    #[test]
    fn g_then_a_letter_jumps_to_its_folder() {
        let p = pending("g", 5_000);
        for (key, action) in [
            ("i", A::GotoInbox),
            ("s", A::GotoStarred),
            ("b", A::GotoSnoozed),
            ("t", A::GotoSent),
            ("d", A::GotoDrafts),
            ("a", A::GotoAll),
        ] {
            assert_eq!(route_shortcut(&ShortcutInput { now: 5_400, ..inp(key) }, Some(&p)), claimed(action), "{key}");
        }
    }

    #[test]
    fn goto_completions_win_over_same_key_singles_while_the_prefix_is_live() {
        let p = pending("g", 5_000);
        let i = ShortcutInput { now: 5_100, ..with_ui("a", ShortcutUiState { has_open_thread: true, ..base() }) };
        assert_eq!(route_shortcut(&i, Some(&p)).action, Some(A::GotoAll));
    }

    #[test]
    fn a_non_goto_key_after_g_cancels_the_prefix_and_routes_fresh() {
        let p = pending("g", 5_000);
        assert_eq!(route_shortcut(&ShortcutInput { now: 5_200, ..inp("c") }, Some(&p)), claimed(A::Compose));
        let x = ShortcutInput { now: 5_200, ..with_ui("x", ShortcutUiState { has_open_thread: true, ..base() }) };
        assert_eq!(route_shortcut(&x, Some(&p)), claimed(A::SelectThread));
    }

    #[test]
    fn x_toggles_selection_of_the_open_conversation() {
        assert_eq!(route(with_ui("x", ShortcutUiState { has_open_thread: true, ..base() })), Some(A::SelectThread));
        assert_eq!(route(inp("x")), None);
        assert_eq!(route(with_ui("x", ShortcutUiState { has_open_thread: true, in_settings: true, ..base() })), None);
    }

    #[test]
    fn star_prefix_then_a_n_r_u_selects() {
        let start = route_shortcut(&ShortcutInput { shift_key: true, now: 3_000, ..inp("*") }, None);
        assert_eq!(start, RouteResult { action: None, pending: Some(pending("*", 3_000)), prevent_default: true });
        for (key, action) in [("a", A::SelectAll), ("n", A::SelectNone), ("r", A::SelectRead), ("u", A::SelectUnread)] {
            let r = route_shortcut(&ShortcutInput { now: 3_400, ..inp(key) }, start.pending.as_ref());
            assert_eq!(r.action, Some(action), "{key}");
        }
    }

    #[test]
    fn star_select_completions_are_inert_in_settings() {
        let p = pending("*", 3_000);
        let i = ShortcutInput { now: 3_200, ..with_ui("a", ShortcutUiState { in_settings: true, ..base() }) };
        assert_eq!(route_shortcut(&i, Some(&p)).action, None);
    }

    #[test]
    fn shift_i_and_u_mark_read_and_unread() {
        let shifted = |key, ui| ShortcutInput { shift_key: true, ..with_ui(key, ui) };
        let open = ShortcutUiState { has_open_thread: true, ..base() };
        assert_eq!(route(shifted("I", open)), Some(A::MarkRead));
        assert_eq!(route(shifted("I", ShortcutUiState { has_selection: true, ..base() })), Some(A::MarkRead));
        assert_eq!(route(shifted("I", base())), None);
        assert_eq!(route(shifted("U", open)), Some(A::MarkUnread));
        assert_eq!(route(shifted("U", base())), None);
        assert_eq!(route(with_ui("i", open)), None);
        assert_eq!(route(with_ui("u", open)), None);
    }

    #[test]
    fn snooze_undo_labels_and_archive_and_advance() {
        let open = ShortcutUiState { has_open_thread: true, ..base() };
        assert_eq!(route(with_ui("b", open)), Some(A::Snooze));
        assert_eq!(route(inp("b")), None);
        assert_eq!(route(with_ui("z", ShortcutUiState { can_undo: true, ..base() })), Some(A::Undo));
        assert_eq!(route(inp("z")), None);
        assert_eq!(route(with_ui("l", open)), Some(A::OpenLabels));
        assert_eq!(route(inp("l")), None);
        assert_eq!(route(with_ui("[", open_ui())), Some(A::ArchiveAndPrev));
        assert_eq!(route(with_ui("]", open_ui())), Some(A::ArchiveAndNext));
        assert_eq!(route(with_ui("[", open)), None);
        assert_eq!(route(with_ui("]", ShortcutUiState { can_archive: true, ..base() })), None);
    }

    // --- wave 3 ---

    #[test]
    fn wave3_gmail_keys() {
        let open = open_ui();
        assert_eq!(route(ShortcutInput { shift_key: true, ..with_ui("!", open) }), Some(A::ReportSpam));
        assert_eq!(route(ShortcutInput { shift_key: true, ..inp("!") }), None);
        assert_eq!(route(ShortcutInput { shift_key: true, ..with_ui("1", open) }), None);
        assert_eq!(route(with_ui("m", open)), Some(A::Mute));
        assert_eq!(route(ShortcutInput { shift_key: true, ..with_ui("+", open) }), Some(A::MarkImportant));
        assert_eq!(route(with_ui("=", open)), Some(A::MarkImportant));
        assert_eq!(route(with_ui("-", open)), Some(A::MarkNotImportant));
        for key in ["+", "=", "-"] {
            assert_eq!(route(inp(key)), None);
        }
        assert_eq!(route(with_ui("v", open)), Some(A::MoveTo));
        assert_eq!(route(inp("v")), None);
    }

    #[test]
    fn gmail_scheme_has_no_delete_forever_print_or_sync_now_keys() {
        assert_eq!(route(ShortcutInput { shift_key: true, ..with_ui("Delete", open_ui()) }), None);
        assert_eq!(route(inp("F9")), None);
        assert_eq!(route_shortcut(&ShortcutInput { ctrl_key: true, ..with_ui("p", open_ui()) }, None), unclaimed());
    }

    #[test]
    fn outlook_delete_forever_vs_trash() {
        let o = |key, shift, ui| ShortcutInput { shift_key: shift, ..ShortcutInput { ui_state: ui, ..outlook(key) } };
        assert_eq!(route(o("Delete", true, open_ui())), Some(A::DeleteForever));
        assert_eq!(route(o("Delete", false, open_ui())), Some(A::Trash));
        assert_eq!(route(o("Delete", true, base())), None);
    }

    #[test]
    fn outlook_move_to_print_and_sync() {
        let o = |key| ShortcutInput { ui_state: open_ui(), ..outlook(key) };
        for modifier in [(true, false), (false, true)] {
            let i = ShortcutInput { ctrl_key: modifier.0, meta_key: modifier.1, shift_key: true, ..o("V") };
            assert_eq!(route(i), Some(A::MoveTo));
        }
        assert_eq!(route_shortcut(&ShortcutInput { ctrl_key: true, ..o("v") }, None), unclaimed());
        let print = route_shortcut(&ShortcutInput { ctrl_key: true, ..o("p") }, None);
        assert_eq!(print, claimed(A::Print));
        assert_eq!(route(ShortcutInput { ctrl_key: true, ..outlook("p") }), None);
        assert_eq!(route(outlook("F9")), Some(A::SyncNow));
        assert_eq!(route(o("F9")), Some(A::SyncNow));
    }

    #[test]
    fn gmail_single_keys_do_nothing_in_outlook() {
        for key in ["!", "m", "+", "=", "-", "v", "c", "/", "j", "k", "#", "s", "r", "e"] {
            assert_eq!(route(ShortcutInput { ui_state: open_ui(), ..outlook(key) }), None, "{key}");
        }
    }

    #[test]
    fn wave3_keys_obey_suppression() {
        assert_eq!(route(ShortcutInput { in_input: true, ..with_ui("m", open_ui()) }), None);
        assert_eq!(route(ShortcutInput { shift_key: true, ..with_ui("!", ShortcutUiState { composer_open: true, ..open_ui() }) }), None);
        assert_eq!(route(with_ui("v", ShortcutUiState { overlay_open: true, ..open_ui() })), None);
        assert_eq!(route(ShortcutInput { shortcuts_enabled: false, ..outlook("F9") }), None);
    }

    // --- outlook scheme ---

    #[test]
    fn bindings_for_scheme_selects_the_right_table() {
        assert!(std::ptr::eq(bindings_for_scheme(ShortcutScheme::Gmail), gmail_bindings()));
        assert!(std::ptr::eq(bindings_for_scheme(ShortcutScheme::Outlook), outlook_bindings()));
    }

    #[test]
    fn outlook_core_actions() {
        assert_eq!(route(ShortcutInput { ctrl_key: true, ..outlook("n") }), Some(A::Compose));
        assert_eq!(route(ShortcutInput { meta_key: true, ..outlook("n") }), Some(A::Compose));
        assert_eq!(route(ShortcutInput { ctrl_key: true, ..outlook("e") }), Some(A::FocusSearch));
        assert_eq!(route(outlook("ArrowDown")), Some(A::NextThread));
        assert_eq!(route(outlook("ArrowUp")), None);
        assert_eq!(route(ShortcutInput { ui_state: open_ui(), ..outlook("ArrowUp") }), Some(A::PrevThread));
        assert_eq!(route(ShortcutInput { ui_state: open_ui(), ..outlook("Backspace") }), Some(A::Archive));
        assert_eq!(route(ShortcutInput { ui_state: ShortcutUiState { has_open_thread: true, ..base() }, ..outlook("Backspace") }), None);
        assert_eq!(route(outlook("Backspace")), None);
        assert_eq!(route(ShortcutInput { ui_state: open_ui(), ..outlook("Delete") }), Some(A::Trash));
        assert_eq!(route(ShortcutInput { ctrl_key: true, ui_state: open_ui(), ..outlook("d") }), Some(A::Trash));
        assert_eq!(route(outlook("Delete")), None);
        assert_eq!(route(ShortcutInput { ctrl_key: true, ..outlook("d") }), None);
        assert_eq!(route(ShortcutInput { ctrl_key: true, ui_state: open_ui(), ..outlook("r") }), Some(A::Reply));
        assert_eq!(route(ShortcutInput { ctrl_key: true, ..outlook("r") }), None);
        assert_eq!(route(ShortcutInput { ui_state: open_ui(), ..outlook("Insert") }), Some(A::ToggleStar));
        assert_eq!(route(outlook("Insert")), None);
    }

    #[test]
    fn outlook_escape_priority_matches_gmail() {
        let both = ShortcutUiState { has_open_thread: true, has_search_query: true, ..base() };
        assert_eq!(route(ShortcutInput { ui_state: both, ..outlook("Escape") }), Some(A::CloseThread));
        assert_eq!(route(ShortcutInput { ui_state: ShortcutUiState { has_search_query: true, ..base() }, ..outlook("Escape") }), Some(A::ClearSearch));
        assert_eq!(route(outlook("Escape")), None);
    }

    #[test]
    fn outlook_chord_policy() {
        assert_eq!(route_shortcut(&ShortcutInput { ctrl_key: true, ..inp("n") }, None), unclaimed());
        for key in ["p", "g", "b", "k"] {
            assert_eq!(route_shortcut(&ShortcutInput { ctrl_key: true, ..outlook(key) }, None), unclaimed(), "{key}");
        }
        assert!(route_shortcut(&ShortcutInput { ctrl_key: true, ..outlook("n") }, None).prevent_default);
        assert_eq!(route(ShortcutInput { ctrl_key: true, alt_key: true, ..outlook("n") }), None);
        assert_eq!(route(ShortcutInput { alt_key: true, ..inp("j") }), None);
        assert_eq!(route(ShortcutInput { ctrl_key: true, in_input: true, ..outlook("n") }), None);
        assert_eq!(route(ShortcutInput { ctrl_key: true, ui_state: ShortcutUiState { composer_open: true, ..base() }, ..outlook("n") }), None);
        assert_eq!(route(ShortcutInput { ctrl_key: true, shortcuts_enabled: false, ..outlook("n") }), None);
        let overlay = ShortcutInput { ctrl_key: true, ui_state: ShortcutUiState { overlay_open: true, ..base() }, ..outlook("n") };
        assert_eq!(route_shortcut(&overlay, None), unclaimed());
    }

    #[test]
    fn outlook_arrows_fall_through_in_settings() {
        let settings = ShortcutUiState { in_settings: true, ..base() };
        assert_eq!(route_shortcut(&ShortcutInput { ui_state: settings, ..outlook("ArrowDown") }, None), unclaimed());
        let open_settings = ShortcutUiState { in_settings: true, ..open_ui() };
        assert_eq!(route_shortcut(&ShortcutInput { ui_state: open_settings, ..outlook("ArrowUp") }, None), unclaimed());
    }

    #[test]
    fn outlook_reply_all_forward_and_folder_jump() {
        let ctrl_shift = |key| ShortcutInput { ctrl_key: true, shift_key: true, ..outlook(key) };
        assert_eq!(route(ShortcutInput { ui_state: open_ui(), ..ctrl_shift("R") }), Some(A::ReplyAll));
        assert_eq!(route(ctrl_shift("R")), None);
        assert_eq!(route(ShortcutInput { ctrl_key: true, ui_state: open_ui(), ..outlook("f") }), Some(A::Forward));
        assert_eq!(route_shortcut(&ShortcutInput { ctrl_key: true, ..outlook("f") }, None), unclaimed());

        let start = route_shortcut(&ShortcutInput { ctrl_key: true, now: 2_000, ..outlook("y") }, None);
        assert_eq!(
            start,
            RouteResult {
                action: None,
                pending: Some(PendingPrefix { prefix: c("y"), at: 2_000 }),
                prevent_default: true
            }
        );
        for (key, action) in [
            ("i", A::GotoInbox),
            ("s", A::GotoStarred),
            ("b", A::GotoSnoozed),
            ("t", A::GotoSent),
            ("d", A::GotoDrafts),
            ("a", A::GotoAll),
        ] {
            let r = route_shortcut(&ShortcutInput { now: 2_400, ..outlook(key) }, start.pending.as_ref());
            assert_eq!(r.action, Some(action), "{key}");
        }
        assert_eq!(route(ctrl_shift("I")), Some(A::GotoInbox));
        assert_eq!(route(outlook("F3")), Some(A::FocusSearch));
        assert_eq!(route_shortcut(&outlook("g"), None), unclaimed());
    }

    #[test]
    fn outlook_selection_read_unread_undo() {
        let ctrl = |key| ShortcutInput { ctrl_key: true, ..outlook(key) };
        assert_eq!(route(ShortcutInput { ui_state: open_ui(), ..ctrl(" ") }), Some(A::SelectThread));
        assert_eq!(route_shortcut(&ctrl(" "), None), unclaimed());
        assert_eq!(route(ctrl("a")), Some(A::SelectAll));
        let settings = ShortcutInput { ui_state: ShortcutUiState { in_settings: true, ..base() }, ..ctrl("a") };
        assert_eq!(route_shortcut(&settings, None), unclaimed());

        let q = |platform, ui| ShortcutInput { platform, ui_state: ui, ..ctrl("q") };
        assert_eq!(route(q(ShortcutPlatform::Windows, open_ui())), Some(A::MarkRead));
        for platform in [ShortcutPlatform::Linux, ShortcutPlatform::Mac] {
            assert_eq!(route_shortcut(&q(platform, open_ui()), None), unclaimed());
        }
        assert_eq!(route(q(ShortcutPlatform::Windows, ShortcutUiState { has_selection: true, ..base() })), Some(A::MarkRead));

        assert_eq!(route(ShortcutInput { ui_state: open_ui(), ..ctrl("u") }), Some(A::MarkUnread));
        assert_eq!(route_shortcut(&ctrl("u"), None), unclaimed());
        assert_eq!(route(ShortcutInput { ui_state: ShortcutUiState { can_undo: true, ..base() }, ..ctrl("z") }), Some(A::Undo));
        assert_eq!(route_shortcut(&ctrl("z"), None), unclaimed());
    }

    // --- engine: sequences & reserved chords over synthetic tables ---

    fn binding(keys: ShortcutKeys, action: ShortcutAction, group: BindingGroup) -> Binding {
        Binding { keys, action, when: None, desc_key: "test.key", group }
    }

    fn seq_table() -> Vec<Binding> {
        vec![
            binding(seq(k("g"), k("i")), A::Compose, BindingGroup::Navigation),
            binding(one(k("x")), A::FocusSearch, BindingGroup::Actions),
        ]
    }

    #[test]
    fn tuple_prefix_starts_a_pending_sequence() {
        let r = route_with_bindings(&seq_table(), &inp("g"), None);
        assert_eq!(r, RouteResult { action: None, pending: Some(pending("g", 1_000)), prevent_default: true });
    }

    #[test]
    fn second_key_completes_within_the_timeout_including_the_boundary() {
        let p = pending("g", 1_000);
        assert_eq!(route_with_bindings(&seq_table(), &ShortcutInput { now: 1_800, ..inp("i") }, Some(&p)), claimed(A::Compose));
        let edge = ShortcutInput { now: 1_000 + SEQUENCE_TIMEOUT_MS, ..inp("i") };
        assert_eq!(route_with_bindings(&seq_table(), &edge, Some(&p)).action, Some(A::Compose));
    }

    #[test]
    fn expired_prefix_is_ignored() {
        let p = pending("g", 1_000);
        let late = ShortcutInput { now: 1_000 + SEQUENCE_TIMEOUT_MS + 1, ..inp("i") };
        assert_eq!(route_with_bindings(&seq_table(), &late, Some(&p)), unclaimed());
    }

    #[test]
    fn non_matching_second_key_routes_fresh() {
        let p = pending("g", 1_000);
        let r = route_with_bindings(&seq_table(), &ShortcutInput { now: 1_200, ..inp("x") }, Some(&p));
        assert_eq!(r, claimed(A::FocusSearch));
    }

    #[test]
    fn a_lone_modifier_neither_routes_nor_cancels_a_live_prefix() {
        let p = pending("g", 1_000);
        let r = route_with_bindings(&seq_table(), &ShortcutInput { shift_key: true, now: 1_100, ..inp("Shift") }, Some(&p));
        assert_eq!(r, RouteResult { action: None, pending: Some(p), prevent_default: false });
    }

    #[test]
    fn suppressed_contexts_drop_the_pending_prefix() {
        let p = pending("g", 1_000);
        let t = seq_table();
        let at = |i: ShortcutInput| route_with_bindings(&t, &i, Some(&p));
        assert_eq!(at(ShortcutInput { now: 1_100, in_input: true, ..inp("i") }), unclaimed());
        assert_eq!(at(ShortcutInput { now: 1_100, ..with_ui("i", ShortcutUiState { composer_open: true, ..base() }) }), unclaimed());
        assert_eq!(at(ShortcutInput { now: 1_100, shortcuts_enabled: false, ..inp("i") }), unclaimed());
        assert_eq!(at(ShortcutInput { now: 1_100, ..with_ui("i", ShortcutUiState { overlay_open: true, ..base() }) }), unclaimed());
        assert_eq!(at(ShortcutInput { now: 1_100, ctrl_key: true, ..inp("i") }), unclaimed());
    }

    #[test]
    fn when_guards_apply_to_sequence_completions() {
        let guarded = vec![Binding { when: Some(open), ..binding(seq(k("g"), k("i")), A::Archive, BindingGroup::Actions) }];
        let p = pending("g", 1_000);
        assert_eq!(route_with_bindings(&guarded, &ShortcutInput { now: 1_100, ..inp("i") }, Some(&p)).action, None);
        let ui = ShortcutUiState { has_open_thread: true, ..base() };
        assert_eq!(route_with_bindings(&guarded, &ShortcutInput { now: 1_100, ..with_ui("i", ui) }, Some(&p)).action, Some(A::Archive));
    }

    #[test]
    fn a_non_matching_key_that_is_itself_a_prefix_starts_a_new_sequence() {
        let extended = vec![
            binding(seq(k("g"), k("i")), A::Compose, BindingGroup::Navigation),
            binding(seq(k("v"), k("w")), A::Archive, BindingGroup::Actions),
            binding(one(k("x")), A::FocusSearch, BindingGroup::Actions),
        ];
        let step1 = route_with_bindings(&extended, &inp("g"), None);
        assert_eq!(step1, RouteResult { action: None, pending: Some(pending("g", 1_000)), prevent_default: true });
        let step2 = route_with_bindings(&extended, &ShortcutInput { now: 1_200, ..inp("v") }, step1.pending.as_ref());
        assert_eq!(step2, RouteResult { action: None, pending: Some(pending("v", 1_200)), prevent_default: true });
        let step3 = route_with_bindings(&extended, &ShortcutInput { now: 1_400, ..inp("w") }, step2.pending.as_ref());
        assert_eq!(step3, claimed(A::Archive));
    }

    #[test]
    fn ctrl_q_reserved_off_windows_and_ctrl_w_everywhere() {
        let reserved = vec![
            binding(one(c("q")), A::Compose, BindingGroup::Compose),
            binding(one(c("w")), A::Trash, BindingGroup::Actions),
        ];
        let q = |platform| ShortcutInput { ctrl_key: true, platform, ..outlook("q") };
        assert_eq!(route_with_bindings(&reserved, &q(ShortcutPlatform::Linux), None).action, None);
        assert_eq!(route_with_bindings(&reserved, &q(ShortcutPlatform::Mac), None).action, None);
        assert_eq!(route_with_bindings(&reserved, &q(ShortcutPlatform::Windows), None).action, Some(A::Compose));
        for platform in [ShortcutPlatform::Linux, ShortcutPlatform::Mac, ShortcutPlatform::Windows] {
            let w = ShortcutInput { ctrl_key: true, platform, ..outlook("w") };
            assert_eq!(route_with_bindings(&reserved, &w, None), unclaimed());
        }
    }

    #[test]
    fn a_ctrl_chord_works_as_a_sequence_prefix_in_outlook() {
        let t = vec![binding(seq(c("y"), k("i")), A::FocusSearch, BindingGroup::Navigation)];
        let start = route_with_bindings(&t, &ShortcutInput { ctrl_key: true, ..outlook("y") }, None);
        assert_eq!(
            start,
            RouteResult { action: None, pending: Some(PendingPrefix { prefix: c("y"), at: 1_000 }), prevent_default: true }
        );
        let done = route_with_bindings(&t, &ShortcutInput { now: 1_400, ..outlook("i") }, start.pending.as_ref());
        assert_eq!(done, claimed(A::FocusSearch));
    }

    #[test]
    fn reserved_chord_guard_covers_prefix_and_completion_loops() {
        let reserved_prefix = vec![binding(seq(c("w"), k("i")), A::FocusSearch, BindingGroup::Navigation)];
        let w = ShortcutInput { ctrl_key: true, ..outlook("w") };
        assert_eq!(route_with_bindings(&reserved_prefix, &w, None), unclaimed());

        let reserved_completion = vec![binding(seq(k("g"), c("q")), A::FocusSearch, BindingGroup::Navigation)];
        let start = route_with_bindings(&reserved_completion, &outlook("g"), None);
        assert_eq!(start.pending, Some(pending("g", 1_000)));
        let q = ShortcutInput { ctrl_key: true, now: 1_200, ..outlook("q") };
        assert_eq!(route_with_bindings(&reserved_completion, &q, start.pending.as_ref()), unclaimed());
    }

    // --- policy tripwires ---

    #[test]
    fn every_ctrl_chord_in_outlook_is_on_the_approved_list() {
        // Any new ctrl-chord must first be approved in the spec and then added here.
        let approved = ["n", "e", "r", "R", "f", "q", "u", "d", "y", "z", " ", "a", "I", "V", "p"];
        for b in outlook_bindings() {
            for ch in chords_of(&b.keys) {
                if ch.ctrl == Some(true) {
                    assert!(approved.contains(&ch.key.as_str()), "unapproved ctrl chord: Ctrl+{}", ch.key);
                }
            }
        }
    }

    #[test]
    fn gmail_bindings_never_contain_ctrl_chords() {
        for b in gmail_bindings() {
            for ch in chords_of(&b.keys) {
                assert!(ch.ctrl != Some(true), "gmail table lists a ctrl chord: {}", ch.key);
            }
        }
    }

    #[test]
    fn overlay_open_suppresses_every_binding_of_both_tables() {
        let ui = ShortcutUiState {
            has_open_thread: true,
            can_archive: true,
            has_search_query: true,
            composer_open: false,
            overlay_open: true,
            in_settings: false,
            has_selection: true,
            can_undo: true,
        };
        fn input_for(ch: &KeyChord, ui: ShortcutUiState) -> ShortcutInput<'_> {
            ShortcutInput {
                shift_key: ch.shift.unwrap_or(false),
                ctrl_key: ch.ctrl.unwrap_or(false),
                platform: ShortcutPlatform::Windows,
                scheme: ShortcutScheme::Outlook,
                ui_state: ui,
                ..inp(&ch.key)
            }
        }
        for table in [gmail_bindings(), outlook_bindings()] {
            for b in table {
                for (i, ch) in chords_of(&b.keys).iter().enumerate() {
                    let pend = (i == 1).then(|| PendingPrefix { prefix: chords_of(&b.keys)[0].clone(), at: 900 });
                    assert_eq!(
                        route_with_bindings(table, &input_for(ch, ui), pend.as_ref()),
                        unclaimed(),
                        "claimed behind overlay: {}",
                        ch.key
                    );
                }
            }
        }
    }

    // --- overrides ---

    fn ov(action: ShortcutAction, keys: Option<ShortcutKeys>) -> SchemeOverrides {
        SchemeOverrides::from([(action, ShortcutOverride { keys })])
    }

    fn keys_of(table: &[Binding]) -> Vec<(ShortcutAction, ShortcutKeys)> {
        table.iter().map(|b| (b.action, b.keys.clone())).collect()
    }

    #[test]
    fn empty_overrides_leave_the_table_identical() {
        let base = gmail_bindings();
        assert_eq!(keys_of(&apply_overrides(base, &SchemeOverrides::new())), keys_of(base));
    }

    #[test]
    fn a_rebind_replaces_keys_at_the_first_default_position() {
        let base = gmail_bindings();
        let out = apply_overrides(base, &ov(A::Archive, Some(one(k("y")))));
        assert_eq!(out.len(), base.len());
        let rows: Vec<_> = out.iter().filter(|b| b.action == A::Archive).collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].keys, one(k("y")));
        assert_eq!(rows[0].desc_key, "shortcuts.action.archive");
        assert_eq!(rows[0].group, BindingGroup::Actions);
        assert!(rows[0].when.is_some());
    }

    #[test]
    fn a_null_override_disables_every_binding_of_the_action() {
        let base = gmail_bindings();
        assert!(base.iter().filter(|b| b.action == A::OpenCheatSheet).count() > 1);
        let out = apply_overrides(base, &ov(A::OpenCheatSheet, None));
        assert!(!out.iter().any(|b| b.action == A::OpenCheatSheet));
    }

    #[test]
    fn rebinding_a_multi_binding_action_collapses_it_to_one_row() {
        let out = apply_overrides(gmail_bindings(), &ov(A::OpenCheatSheet, Some(one(k("h")))));
        let rows: Vec<_> = out.iter().filter(|b| b.action == A::OpenCheatSheet).collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].keys, one(k("h")));
    }

    #[test]
    fn an_override_for_an_action_absent_from_the_scheme_is_ignored() {
        let base = outlook_bindings(); // outlook has no 'mute' binding
        assert_eq!(keys_of(&apply_overrides(base, &ov(A::Mute, Some(one(k("x")))))), keys_of(base));
    }

    #[test]
    fn route_shortcut_honours_rebinds_disables_and_stolen_keys() {
        let ui = open_ui();
        let rebind = ov(A::Archive, Some(one(k("y"))));
        let with = |key, o| ShortcutInput { overrides: Some(o), ..with_ui(key, ui) };
        assert_eq!(route(with("y", &rebind)), Some(A::Archive));
        assert_eq!(route(with("e", &rebind)), None);
        let disabled = ov(A::Archive, None);
        assert_eq!(route(with("e", &disabled)), None);
        let mut steal = ov(A::Reply, Some(one(k("e"))));
        steal.insert(A::Archive, ShortcutOverride { keys: None });
        assert_eq!(route(with("e", &steal)), Some(A::Reply));
    }

    // --- chords & validation ---

    #[test]
    fn chord_from_event_maps_ctrl_or_meta_and_keeps_shift_only_when_set() {
        let ev = |key, shift_key, ctrl_key, meta_key| ChordEvent { key, shift_key, ctrl_key, meta_key, alt_key: false };
        assert_eq!(chord_from_event(&ev("a", false, true, false)), KeyChord { key: "a".into(), shift: None, ctrl: Some(true) });
        assert_eq!(chord_from_event(&ev("a", false, false, true)), KeyChord { key: "a".into(), shift: None, ctrl: Some(true) });
        assert_eq!(chord_from_event(&ev("V", true, true, false)), KeyChord { key: "V".into(), shift: Some(true), ctrl: Some(true) });
        assert_eq!(chord_from_event(&ev("e", false, false, false)), k("e"));
    }

    fn ev<'a>(key: &'a str, f: impl FnOnce(&mut ChordEvent<'a>)) -> ChordEvent<'a> {
        let mut e = ChordEvent { key, shift_key: false, ctrl_key: false, meta_key: false, alt_key: false };
        f(&mut e);
        e
    }

    #[test]
    fn validate_chord_rejections() {
        use ShortcutPlatform::*;
        let outlook = ShortcutScheme::Outlook;
        let gmail = ShortcutScheme::Gmail;
        assert_eq!(validate_chord(&ev("Control", |e| e.ctrl_key = true), outlook, Linux), Err("shortcutEditor.invalid.modifierOnly"));
        assert!(validate_chord(&ev("j", |e| e.alt_key = true), gmail, Linux).is_err());
        assert_eq!(validate_chord(&ev("j", |e| e.alt_key = true), outlook, Linux), Err("shortcutEditor.invalid.alt"));
        assert_eq!(validate_chord(&ev("w", |e| e.ctrl_key = true), outlook, Linux), Err("shortcutEditor.invalid.reserved"));
        assert!(validate_chord(&ev("q", |e| e.ctrl_key = true), outlook, Linux).is_err());
        assert!(validate_chord(&ev("q", |e| e.ctrl_key = true), outlook, Mac).is_err());
        assert!(validate_chord(&ev("q", |e| e.ctrl_key = true), outlook, Windows).is_ok());
        assert_eq!(validate_chord(&ev("r", |e| e.ctrl_key = true), gmail, Linux), Err("shortcutEditor.invalid.gmailChord"));
        assert!(validate_chord(&ev("r", |e| e.ctrl_key = true), outlook, Linux).is_ok());
    }

    #[test]
    fn validate_chord_accepts_plain_keys_and_shift_pairs() {
        assert!(validate_chord(&ev("y", |_| {}), ShortcutScheme::Gmail, ShortcutPlatform::Linux).is_ok());
        assert!(validate_chord(&ev("I", |e| e.shift_key = true), ShortcutScheme::Gmail, ShortcutPlatform::Linux).is_ok());
    }

    #[test]
    fn find_conflicts_reports_other_actions_ignoring_self() {
        let effective = gmail_bindings();
        assert!(find_conflicts(effective, &one(k("e")), A::Reply).contains(&A::Archive));
        assert!(!find_conflicts(effective, &one(k("e")), A::Archive).contains(&A::Archive));
        assert!(find_conflicts(effective, &one(k("y")), A::Reply).is_empty());
    }

    #[test]
    fn find_conflicts_matches_sequences_whole() {
        let effective = gmail_bindings();
        assert!(find_conflicts(effective, &seq(k("g"), k("i")), A::Reply).contains(&A::GotoInbox));
        assert!(!find_conflicts(effective, &one(k("g")), A::Reply).contains(&A::GotoInbox));
    }

    #[test]
    fn prefix_collisions() {
        let gmail = gmail_bindings();
        assert!(has_prefix_collision(gmail, &one(k("g")), A::Compose));
        assert!(has_prefix_collision(gmail, &one(k("*")), A::Compose));
        assert!(!has_prefix_collision(gmail, &one(k("y")), A::Compose));
        assert!(has_prefix_collision(gmail, &seq(k("e"), k("x")), A::Compose));
        assert!(!has_prefix_collision(gmail, &seq(k("h"), k("x")), A::Compose));
        assert!(!has_prefix_collision(gmail, &seq(k("g"), k("x")), A::Compose));
    }

    // --- display ---

    #[test]
    fn format_keys_renders_letters_symbols_and_special_keys() {
        use ShortcutPlatform::*;
        assert_eq!(format_keys(&one(k("c")), Windows, &t), "C");
        assert_eq!(format_keys(&one(k("/")), Windows, &t), "/");
        assert_eq!(format_keys(&one(k("#")), Windows, &t), "#");
        assert_eq!(format_keys(&one(k("?")), Windows, &t), "?");
        assert_eq!(format_keys(&one(k("Escape")), Linux, &t), "Esc");
        assert_eq!(format_keys(&one(k("ArrowUp")), Linux, &t), "↑");
        assert_eq!(format_keys(&one(k("ArrowDown")), Linux, &t), "↓");
        assert_eq!(format_keys(&one(k("Backspace")), Linux, &t), "Backspace");
        assert_eq!(format_keys(&one(k("F1")), Linux, &t), "F1");
        assert_eq!(format_keys(&one(k(" ")), Linux, &t), "Space");
    }

    #[test]
    fn format_keys_renders_cmd_or_ctrl_per_platform() {
        use ShortcutPlatform::*;
        assert_eq!(format_keys(&one(c("n")), Windows, &t), "Ctrl+N");
        assert_eq!(format_keys(&one(c("n")), Linux, &t), "Ctrl+N");
        assert_eq!(format_keys(&one(c("n")), Mac, &t), "⌘N");
        assert_eq!(format_keys(&one(cs("R")), Mac, &t), "Shift+⌘R");
        assert_eq!(format_keys(&one(cs("R")), Windows, &t), "Ctrl+Shift+R");
        assert_eq!(format_keys(&one(cs("R")), Linux, &t), "Ctrl+Shift+R");
        assert_eq!(format_keys(&one(s("I")), Mac, &t), "Shift+I");
    }

    #[test]
    fn format_keys_renders_sequences_with_the_localised_connector() {
        assert_eq!(format_keys(&seq(k("g"), k("i")), ShortcutPlatform::Linux, &t), "G then I");
        assert_eq!(format_keys(&seq(c("y"), k("i")), ShortcutPlatform::Windows, &t), "Ctrl+Y then I");
    }

    #[test]
    fn cheat_sheet_groups_in_fixed_order_merging_rows_by_desc_key() {
        let table = vec![
            binding(one(k("Delete")), A::Trash, BindingGroup::Actions),
            binding(one(c("d")), A::Trash, BindingGroup::Actions),
            binding(one(k("c")), A::Compose, BindingGroup::Compose),
        ]
        .into_iter()
        .map(|b| Binding { desc_key: action_desc_key(b.action), ..b })
        .collect::<Vec<_>>();
        let groups = cheat_sheet_groups(&table, ShortcutPlatform::Windows, &t);
        assert_eq!(groups.iter().map(|g| g.group).collect::<Vec<_>>(), [BindingGroup::Compose, BindingGroup::Actions]);
        assert_eq!(groups[0].label_key, "shortcuts.group.compose");
        assert_eq!(groups[1].rows, [CheatSheetRow { desc_key: "shortcuts.action.trash", keys: "Delete / Ctrl+D".into() }]);
    }

    #[test]
    fn reserved_chords_are_hidden_from_the_cheat_sheet_where_reserved() {
        let keys = |p| cheat_sheet_groups(outlook_bindings(), p, &t).into_iter().flat_map(|g| g.rows).map(|r| r.keys).collect::<Vec<_>>();
        assert!(!keys(ShortcutPlatform::Linux).iter().any(|k| k.contains("Ctrl+Q")));
        assert!(keys(ShortcutPlatform::Windows).iter().any(|k| k.contains("Ctrl+Q")));
    }

    #[test]
    fn cheat_sheet_covers_every_binding_of_both_real_tables() {
        for table in [gmail_bindings(), outlook_bindings()] {
            let rows = cheat_sheet_groups(table, ShortcutPlatform::Windows, &t).into_iter().flat_map(|g| g.rows).count();
            let mut descs: Vec<_> = table.iter().map(|b| b.desc_key).collect();
            descs.sort_unstable();
            descs.dedup();
            assert_eq!(rows, descs.len());
        }
    }

    #[test]
    fn editable_rows_one_per_action_in_fixed_group_order() {
        let groups = editable_shortcut_rows(ShortcutScheme::Gmail, &SchemeOverrides::new(), ShortcutPlatform::Linux, &t);
        assert_eq!(groups.iter().map(|g| g.group).collect::<Vec<_>>(), GROUP_ORDER);
        for g in &groups {
            let mut actions: Vec<_> = g.rows.iter().map(|r| r.action).collect();
            let n = actions.len();
            actions.sort();
            actions.dedup();
            assert_eq!(actions.len(), n);
        }
        let archive = groups.iter().find(|g| g.group == BindingGroup::Actions).unwrap().rows.iter().find(|r| r.action == A::Archive).unwrap();
        assert_eq!(archive, &EditableRow { action: A::Archive, desc_key: "shortcuts.action.archive", keys: "E".into(), disabled: false, overridden: false });
    }

    #[test]
    fn editable_rows_reflect_a_rebind_and_a_disable() {
        let mut overrides = ov(A::Archive, Some(one(k("y"))));
        overrides.insert(A::Snooze, ShortcutOverride { keys: None });
        let rows: Vec<_> = editable_shortcut_rows(ShortcutScheme::Gmail, &overrides, ShortcutPlatform::Linux, &t)
            .into_iter()
            .flat_map(|g| g.rows)
            .collect();
        let archive = rows.iter().find(|r| r.action == A::Archive).unwrap();
        assert_eq!((archive.overridden, archive.disabled, archive.keys.as_str()), (true, false, "Y"));
        let snooze = rows.iter().find(|r| r.action == A::Snooze).unwrap();
        assert_eq!((snooze.overridden, snooze.disabled, snooze.keys.as_str()), (true, true, ""));
    }

    #[test]
    fn every_action_has_a_desc_key_in_both_tables() {
        for b in gmail_bindings().iter().chain(outlook_bindings()) {
            assert_eq!(b.desc_key, action_desc_key(b.action));
            assert!(b.desc_key.starts_with("shortcuts.action."));
        }
    }
}
