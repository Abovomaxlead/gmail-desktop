/**
 * Pure keyboard-shortcut engine. Defines per-scheme (gmail/outlook) binding
 * tables and an interpreter that routes a keydown snapshot (with sequence-
 * prefix and reserved-chord handling) to a ShortcutAction. The same tables
 * drive runtime routing, the cheat-sheet overlay, and the shortcut
 * customization modal (override/validate/conflict-check helpers). No DOM
 * access or side effects — App.tsx owns the actual event listener and
 * handler wiring.
 */

// Pure keyboard-shortcut engine. The old routeShortcut() hardcoded ten
// bindings in a switch; it is now an interpreter over per-scheme binding
// tables (spec: docs/superpowers/specs/2026-07-14-shortcut-schemes-design.md).
// The tables are the single source of truth for (a) runtime routing, (b) the
// cheat-sheet overlay, (c) the tests. No DOM access, no side effects —
// App.tsx owns the one document-level listener and the actual handler wiring.

import type { ShortcutScheme } from '../../../shared/settings'
import type { KeyChord, ShortcutAction, SchemeOverrides } from '../../../shared/shortcuts'
export type { KeyChord, ShortcutAction } from '../../../shared/shortcuts'
import type { TFunction } from '../i18n'

export interface ShortcutUiState {
  /** A thread is currently open in the reader. */
  hasOpenThread: boolean
  /** The open thread's archive affordance is meaningful (reader's chip.kind === 'inbox'). */
  canArchive: boolean
  /** The current view is a search with a live query (there's something to clear). */
  hasSearchQuery: boolean
  /** The composer is open. It's its own input context — the router stays fully inert. */
  composerOpen: boolean
  /**
   * A modal overlay (cheat sheet, attachment preview, …) is open. The
   * overlay owns its own keys — the router stays fully inert, like
   * composerOpen.
   */
  overlayOpen: boolean
  /**
   * The current view is Settings. There's no thread list there, so
   * nextThread/prevThread bindings (j/k, ArrowUp/ArrowDown) must stay
   * unclaimed — leaving them unclaimed (not routed-then-ignored) is what
   * lets native arrow-key scrolling keep working.
   */
  inSettings: boolean
  /** At least one thread row is selected in the list (bulk-action context). */
  hasSelection: boolean
  /** An outbox entry is still inside its undo-send window ("z" has a target). */
  canUndo: boolean
}

/** Cheat-sheet grouping (spec: Compose / Navigation / Actions / Selection). */
export type BindingGroup = 'compose' | 'navigation' | 'actions' | 'selection'

export type Binding = {
  /** A single chord, or a two-key sequence [prefix, then]. */
  keys: KeyChord | [KeyChord, KeyChord]
  action: ShortcutAction
  when?: (ui: ShortcutUiState) => boolean
  /** i18n key naming the action in the cheat sheet (must exist in en.ts + nl.ts). */
  descKey: string
  group: BindingGroup
}

/** A live two-key sequence: the prefix chord plus the input.now it was pressed at. */
export type PendingPrefix = { prefix: KeyChord; at: number }

export type ShortcutPlatform = 'linux' | 'mac' | 'windows'

export interface ShortcutInput {
  key: string
  shiftKey: boolean
  ctrlKey: boolean
  metaKey: boolean
  altKey: boolean
  /** Focus is in an INPUT/TEXTAREA/SELECT, or a contentEditable element. */
  inInput: boolean
  /** The persisted `shortcuts` setting. */
  shortcutsEnabled: boolean
  /** The active scheme (the persisted `shortcutScheme` setting from Task 4 on). */
  scheme: ShortcutScheme
  /** For the reserved-chord guard: Ctrl/Cmd+Q shadows app quit off Windows. */
  platform: ShortcutPlatform
  /** Injected clock (Date.now() at the call site) — keeps sequence timeouts pure. */
  now: number
  /** The active scheme's user overrides (rebinds / disables). Absent ≡ {}. */
  overrides?: SchemeOverrides
  uiState: ShortcutUiState
}

export interface RouteResult {
  action: ShortcutAction | null
  /** The pending prefix to carry into the next keydown (App stores it in a ref). */
  pending: PendingPrefix | null
  /** True when the router claimed the key — the caller must e.preventDefault(). */
  preventDefault: boolean
}

export function detectPlatform(navPlatform: string): ShortcutPlatform {
  if (/mac/i.test(navPlatform)) return 'mac'
  if (/linux/i.test(navPlatform)) return 'linux'
  return 'windows'
}

// Today's ten Gmail-style bindings, byte-for-byte the old switch. Table order
// matters only for Escape: closeThread is listed before clearSearch, so the
// first matching `when` wins — that IS the Escape priority rule.
export const gmailBindings: Binding[] = [
  { keys: { key: 'Escape' }, action: 'closeThread', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.closeThread', group: 'navigation' },
  { keys: { key: 'Escape' }, action: 'clearSearch', when: (ui) => ui.hasSearchQuery, descKey: 'shortcuts.action.clearSearch', group: 'navigation' },
  { keys: { key: 'c' }, action: 'compose', descKey: 'shortcuts.action.compose', group: 'compose' },
  { keys: { key: '/' }, action: 'focusSearch', descKey: 'shortcuts.action.focusSearch', group: 'navigation' },
  { keys: { key: 'j' }, action: 'nextThread', when: (ui) => !ui.inSettings, descKey: 'shortcuts.action.nextThread', group: 'navigation' },
  { keys: { key: 'k' }, action: 'prevThread', when: (ui) => ui.hasOpenThread && !ui.inSettings, descKey: 'shortcuts.action.prevThread', group: 'navigation' },
  { keys: { key: 'e' }, action: 'archive', when: (ui) => ui.hasOpenThread && ui.canArchive, descKey: 'shortcuts.action.archive', group: 'actions' },
  { keys: { key: '#' }, action: 'trash', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.trash', group: 'actions' },
  { keys: { key: 'r' }, action: 'reply', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.reply', group: 'actions' },
  { keys: { key: 's' }, action: 'toggleStar', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.toggleStar', group: 'actions' },
  { keys: { key: '?' }, action: 'openCheatSheet', descKey: 'shortcuts.action.openCheatSheet', group: 'actions' },
  { keys: { key: 'F1' }, action: 'openCheatSheet', descKey: 'shortcuts.action.openCheatSheet', group: 'actions' },
  { keys: { key: 'a' }, action: 'replyAll', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.replyAll', group: 'actions' },
  { keys: { key: 'f' }, action: 'forward', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.forward', group: 'actions' },
  // Go-to-folder sequences. Gmail's "all mail" (g then a) maps to the app's
  // Archive view — the sidebar's ARCHIVE view replaces All Mail here.
  { keys: [{ key: 'g' }, { key: 'i' }], action: 'gotoInbox', descKey: 'shortcuts.action.gotoInbox', group: 'navigation' },
  { keys: [{ key: 'g' }, { key: 's' }], action: 'gotoStarred', descKey: 'shortcuts.action.gotoStarred', group: 'navigation' },
  { keys: [{ key: 'g' }, { key: 'b' }], action: 'gotoSnoozed', descKey: 'shortcuts.action.gotoSnoozed', group: 'navigation' },
  { keys: [{ key: 'g' }, { key: 't' }], action: 'gotoSent', descKey: 'shortcuts.action.gotoSent', group: 'navigation' },
  { keys: [{ key: 'g' }, { key: 'd' }], action: 'gotoDrafts', descKey: 'shortcuts.action.gotoDrafts', group: 'navigation' },
  { keys: [{ key: 'g' }, { key: 'a' }], action: 'gotoAll', descKey: 'shortcuts.action.gotoAll', group: 'navigation' },
  { keys: { key: 'x' }, action: 'selectThread', when: (ui) => ui.hasOpenThread && !ui.inSettings, descKey: 'shortcuts.action.selectThread', group: 'selection' },
  { keys: [{ key: '*' }, { key: 'a' }], action: 'selectAll', when: (ui) => !ui.inSettings, descKey: 'shortcuts.action.selectAll', group: 'selection' },
  { keys: [{ key: '*' }, { key: 'n' }], action: 'selectNone', when: (ui) => !ui.inSettings, descKey: 'shortcuts.action.selectNone', group: 'selection' },
  { keys: [{ key: '*' }, { key: 'r' }], action: 'selectRead', when: (ui) => !ui.inSettings, descKey: 'shortcuts.action.selectRead', group: 'selection' },
  { keys: [{ key: '*' }, { key: 'u' }], action: 'selectUnread', when: (ui) => !ui.inSettings, descKey: 'shortcuts.action.selectUnread', group: 'selection' },
  { keys: { key: 'I', shift: true }, action: 'markRead', when: (ui) => ui.hasSelection || ui.hasOpenThread, descKey: 'shortcuts.action.markRead', group: 'actions' },
  { keys: { key: 'U', shift: true }, action: 'markUnread', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.markUnread', group: 'actions' },
  { keys: { key: 'b' }, action: 'snooze', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.snooze', group: 'actions' },
  { keys: { key: 'z' }, action: 'undo', when: (ui) => ui.canUndo, descKey: 'shortcuts.action.undo', group: 'actions' },
  { keys: { key: 'l' }, action: 'openLabels', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.openLabels', group: 'actions' },
  { keys: { key: '[' }, action: 'archiveAndPrev', when: (ui) => ui.hasOpenThread && ui.canArchive, descKey: 'shortcuts.action.archiveAndPrev', group: 'actions' },
  { keys: { key: ']' }, action: 'archiveAndNext', when: (ui) => ui.hasOpenThread && ui.canArchive, descKey: 'shortcuts.action.archiveAndNext', group: 'actions' },
  // Wave 3. '!' and '+' match the PRODUCED character, so shift stays
  // undeclared (same layout-independence rule as '#'); '=' doubles for
  // important because Gmail itself binds both = and +.
  { keys: { key: '!' }, action: 'reportSpam', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.reportSpam', group: 'actions' },
  { keys: { key: 'm' }, action: 'mute', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.mute', group: 'actions' },
  { keys: { key: '+' }, action: 'markImportant', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.markImportant', group: 'actions' },
  { keys: { key: '=' }, action: 'markImportant', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.markImportant', group: 'actions' },
  { keys: { key: '-' }, action: 'markNotImportant', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.markNotImportant', group: 'actions' },
  { keys: { key: 'v' }, action: 'moveTo', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.moveTo', group: 'actions' },
]

// Classic-Outlook vocabulary for the same ten actions (spec Wave 1). Same
// Escape-priority ordering rule as gmailBindings. Ctrl means CmdOrCtrl.
export const outlookBindings: Binding[] = [
  { keys: { key: 'Escape' }, action: 'closeThread', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.closeThread', group: 'navigation' },
  { keys: { key: 'Escape' }, action: 'clearSearch', when: (ui) => ui.hasSearchQuery, descKey: 'shortcuts.action.clearSearch', group: 'navigation' },
  { keys: { key: 'n', ctrl: true }, action: 'compose', descKey: 'shortcuts.action.compose', group: 'compose' },
  { keys: { key: 'e', ctrl: true }, action: 'focusSearch', descKey: 'shortcuts.action.focusSearch', group: 'navigation' },
  { keys: { key: 'ArrowDown' }, action: 'nextThread', when: (ui) => !ui.inSettings, descKey: 'shortcuts.action.nextThread', group: 'navigation' },
  { keys: { key: 'ArrowUp' }, action: 'prevThread', when: (ui) => ui.hasOpenThread && !ui.inSettings, descKey: 'shortcuts.action.prevThread', group: 'navigation' },
  { keys: { key: 'Backspace' }, action: 'archive', when: (ui) => ui.hasOpenThread && ui.canArchive, descKey: 'shortcuts.action.archive', group: 'actions' },
  // Wave-3 review constraint: matching is shift-agnostic when a chord leaves
  // `shift` undeclared and the first match wins — so plain Delete MUST pin
  // `shift: false`, and Shift+Delete is ALSO ordered first (belt and braces).
  { keys: { key: 'Delete', shift: true }, action: 'deleteForever', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.deleteForever', group: 'actions' },
  { keys: { key: 'Delete', shift: false }, action: 'trash', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.trash', group: 'actions' },
  { keys: { key: 'd', ctrl: true }, action: 'trash', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.trash', group: 'actions' },
  { keys: { key: 'r', ctrl: true }, action: 'reply', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.reply', group: 'actions' },
  { keys: { key: 'R', ctrl: true, shift: true }, action: 'replyAll', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.replyAll', group: 'actions' },
  { keys: { key: 'f', ctrl: true }, action: 'forward', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.forward', group: 'actions' },
  { keys: { key: 'Insert' }, action: 'toggleStar', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.toggleStar', group: 'actions' },
  { keys: { key: '?' }, action: 'openCheatSheet', descKey: 'shortcuts.action.openCheatSheet', group: 'actions' },
  { keys: { key: 'F1' }, action: 'openCheatSheet', descKey: 'shortcuts.action.openCheatSheet', group: 'actions' },
  // Classic Outlook's Ctrl+Y "go to folder" dialog, flattened into a sequence
  // over the same letters as the gmail scheme. Ctrl+Shift+I is the direct
  // inbox jump; both share a descKey so the cheat sheet merges them.
  { keys: [{ key: 'y', ctrl: true }, { key: 'i' }], action: 'gotoInbox', descKey: 'shortcuts.action.gotoInbox', group: 'navigation' },
  { keys: [{ key: 'y', ctrl: true }, { key: 's' }], action: 'gotoStarred', descKey: 'shortcuts.action.gotoStarred', group: 'navigation' },
  { keys: [{ key: 'y', ctrl: true }, { key: 'b' }], action: 'gotoSnoozed', descKey: 'shortcuts.action.gotoSnoozed', group: 'navigation' },
  { keys: [{ key: 'y', ctrl: true }, { key: 't' }], action: 'gotoSent', descKey: 'shortcuts.action.gotoSent', group: 'navigation' },
  { keys: [{ key: 'y', ctrl: true }, { key: 'd' }], action: 'gotoDrafts', descKey: 'shortcuts.action.gotoDrafts', group: 'navigation' },
  { keys: [{ key: 'y', ctrl: true }, { key: 'a' }], action: 'gotoAll', descKey: 'shortcuts.action.gotoAll', group: 'navigation' },
  { keys: { key: 'I', ctrl: true, shift: true }, action: 'gotoInbox', descKey: 'shortcuts.action.gotoInbox', group: 'navigation' },
  { keys: { key: 'F3' }, action: 'focusSearch', descKey: 'shortcuts.action.focusSearch', group: 'navigation' },
  { keys: { key: ' ', ctrl: true }, action: 'selectThread', when: (ui) => ui.hasOpenThread && !ui.inSettings, descKey: 'shortcuts.action.selectThread', group: 'selection' },
  { keys: { key: 'a', ctrl: true }, action: 'selectAll', when: (ui) => !ui.inSettings, descKey: 'shortcuts.action.selectAll', group: 'selection' },
  { keys: { key: 'q', ctrl: true }, action: 'markRead', when: (ui) => ui.hasSelection || ui.hasOpenThread, descKey: 'shortcuts.action.markRead', group: 'actions' },
  { keys: { key: 'u', ctrl: true }, action: 'markUnread', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.markUnread', group: 'actions' },
  { keys: { key: 'z', ctrl: true }, action: 'undo', when: (ui) => ui.canUndo, descKey: 'shortcuts.action.undo', group: 'actions' },
  // Wave 3. Ctrl+Shift+<letter> produces the UPPERCASE character in e.key, so
  // the chord declares 'V' + shift:true — the pair a real keystroke emits.
  { keys: { key: 'V', ctrl: true, shift: true }, action: 'moveTo', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.moveTo', group: 'actions' },
  { keys: { key: 'p', ctrl: true }, action: 'print', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.print', group: 'actions' },
  { keys: { key: 'F9' }, action: 'syncNow', descKey: 'shortcuts.action.syncNow', group: 'actions' },
]

export function bindingsForScheme(scheme: ShortcutScheme): Binding[] {
  return scheme === 'outlook' ? outlookBindings : gmailBindings
}

/**
 * Merge a scheme's user overrides onto its default binding table (the one-
 * action-one-binding model). For each action with an override: `keys: null`
 * drops all its bindings (disabled); a chord/sequence replaces the action with
 * ONE binding — emitted at the position of its first default binding, carrying
 * that binding's descKey/group/when — and its other default bindings are
 * dropped (collapse-to-one). Actions without an override pass through
 * unchanged; an override for an action absent from this scheme is ignored.
 * Table order is otherwise preserved, so Escape priority and reserved-chord
 * filtering downstream keep working. Consumed by routeShortcut (below) and the
 * cheat sheet, so custom keys and disabled actions propagate everywhere.
 */
export function applyOverrides(bindings: Binding[], overrides: SchemeOverrides): Binding[] {
  const result: Binding[] = []
  const emitted = new Set<ShortcutAction>()
  for (const b of bindings) {
    const ov = overrides[b.action]
    if (ov === undefined) {
      result.push(b)
      continue
    }
    if (ov.keys === null) continue // disabled — drop every binding of this action
    if (emitted.has(b.action)) continue // collapse — only the first position emits
    emitted.add(b.action)
    result.push({ ...b, keys: ov.keys })
  }
  return result
}

/** A sequence prefix expires this many ms after it was pressed (spec: 1500). */
export const SEQUENCE_TIMEOUT_MS = 1500

// Keydowns of the modifier keys themselves; they must not cancel a pending
// sequence (the user may be mid-chord) and never route.
const MODIFIER_KEYS = new Set(['Control', 'Meta', 'Alt', 'Shift'])

function sameChord(a: KeyChord, b: KeyChord): boolean {
  return a.key === b.key && !!a.shift === !!b.shift && !!a.ctrl === !!b.ctrl
}

function chordMatches(chord: KeyChord, input: ShortcutInput): boolean {
  if (input.key !== chord.key) return false
  if ((input.ctrlKey || input.metaKey) !== (chord.ctrl ?? false)) return false
  if (input.altKey) return false
  if (chord.shift !== undefined && input.shiftKey !== chord.shift) return false
  return true
}

function none(): RouteResult {
  return { action: null, pending: null, preventDefault: false }
}

// Chords the app must never claim: Ctrl+W (close window) everywhere, and
// Ctrl/Cmd+Q wherever the platform routes it to app quit (linux, mac).
// DevTools chords and Ctrl+C/V/X/A/Z need no entry — the router only claims
// what a table lists (outlook) or no chords at all (gmail), and inInput is
// already fully inert, so those always fall through untouched.
function isReservedChord(chord: KeyChord, platform: ShortcutPlatform): boolean {
  if (!chord.ctrl) return false
  if (chord.key === 'w') return true
  if (chord.key === 'q' && platform !== 'windows') return true
  return false
}

/**
 * Routes one keydown snapshot against a binding table.
 *
 * Suppression rules (unchanged from the old router):
 * - shortcutsEnabled=false → inert for everything.
 * - composerOpen → inert for everything, including Escape.
 * - overlayOpen → inert for everything, including Escape (the overlay owns
 *   Escape via its own capture-phase listener).
 * - inInput → inert for everything, including Escape.
 *   (All four also drop any pending sequence prefix.)
 * - Chord policy is per-scheme: gmail rejects every ctrl/meta chord; outlook
 *   claims only chords its table lists; alt chords are never claimed.
 *
 * Exported separately from routeShortcut so engine tests can drive synthetic
 * binding tables (sequences in Task 2, reserved chords in Task 3).
 */
export function routeWithBindings(
  bindings: Binding[],
  input: ShortcutInput,
  pending: PendingPrefix | null,
): RouteResult {
  if (!input.shortcutsEnabled) return none()
  if (input.uiState.composerOpen) return none()
  if (input.uiState.overlayOpen) return none()
  if (input.inInput) return none()
  if (MODIFIER_KEYS.has(input.key)) return { action: null, pending, preventDefault: false }

  // Chord policy (the scheme-defining difference): alt chords are never
  // claimed by any scheme; the gmail scheme rejects every ctrl/meta chord
  // (today's rule); the outlook scheme claims only chords its table lists —
  // everything else falls through to the browser/Electron unclaimed.
  if (input.altKey) return none()
  if (input.scheme === 'gmail' && (input.ctrlKey || input.metaKey)) return none()

  // 1. A live (unexpired) prefix: try to complete a sequence. A non-matching
  //    key cancels the prefix and falls through to fresh routing below —
  //    stale prefixes can never fire minutes later (spec edge case).
  if (pending !== null && input.now - pending.at <= SEQUENCE_TIMEOUT_MS) {
    for (const b of bindings) {
      if (!Array.isArray(b.keys)) continue
      if (!sameChord(b.keys[0], pending.prefix)) continue
      if (isReservedChord(b.keys[1], input.platform)) continue
      if (!chordMatches(b.keys[1], input)) continue
      if (b.when && !b.when(input.uiState)) continue
      return { action: b.action, pending: null, preventDefault: true }
    }
  }

  // 2. Fresh keystroke: only keys that appear as a tuple prefix in the active
  //    table start a sequence (claimed). Prefix keys never double as singles.
  for (const b of bindings) {
    if (!Array.isArray(b.keys)) continue
    if (isReservedChord(b.keys[0], input.platform)) continue
    if (!chordMatches(b.keys[0], input)) continue
    return { action: null, pending: { prefix: b.keys[0], at: input.now }, preventDefault: true }
  }

  // 3. Single-chord bindings: first match with a passing guard wins (this
  //    table order IS the Escape closeThread > clearSearch priority).
  for (const b of bindings) {
    if (Array.isArray(b.keys)) continue
    if (isReservedChord(b.keys, input.platform)) continue
    if (!chordMatches(b.keys, input)) continue
    if (b.when && !b.when(input.uiState)) continue
    return { action: b.action, pending: null, preventDefault: true }
  }
  return none()
}

/** Routes against the active scheme's table with user overrides applied. */
export function routeShortcut(input: ShortcutInput, pending: PendingPrefix | null): RouteResult {
  return routeWithBindings(applyOverrides(bindingsForScheme(input.scheme), input.overrides ?? {}), input, pending)
}

// ---------------------------------------------------------------------------
// Cheat-sheet presentation (pure; the overlay component just renders this).

const KEY_LABELS: Record<string, string> = {
  Escape: 'Esc',
  ArrowUp: '↑',
  ArrowDown: '↓',
  ' ': 'Space',
}

function chordLabel(chord: KeyChord, platform: ShortcutPlatform): string {
  const base = KEY_LABELS[chord.key] ?? (chord.key.length === 1 ? chord.key.toUpperCase() : chord.key)
  const shift = chord.shift ? 'Shift+' : ''
  const mod = chord.ctrl ? (platform === 'mac' ? '⌘' : 'Ctrl+') : ''
  // macOS convention orders shift before the command key (⇧⌘R); on
  // windows/linux Ctrl comes first (Ctrl+Shift+R).
  return platform === 'mac' ? shift + mod + base : mod + shift + base
}

/** Human-readable key label(s) for a binding: 'Ctrl+N', 'Esc', 'G then I'. */
export function formatKeys(keys: KeyChord | [KeyChord, KeyChord], platform: ShortcutPlatform, t: TFunction): string {
  if (Array.isArray(keys)) {
    return t('shortcuts.then', { first: chordLabel(keys[0], platform), second: chordLabel(keys[1], platform) })
  }
  return chordLabel(keys, platform)
}

export interface CheatSheetRow {
  descKey: string
  /** Already-formatted key label(s); alternatives joined with ' / '. */
  keys: string
}

export interface CheatSheetGroup {
  group: BindingGroup
  labelKey: string
  rows: CheatSheetRow[]
}

export const GROUP_LABEL_KEYS: Record<BindingGroup, string> = {
  compose: 'shortcuts.group.compose',
  navigation: 'shortcuts.group.navigation',
  actions: 'shortcuts.group.actions',
  selection: 'shortcuts.group.selection',
}

const GROUP_ORDER: BindingGroup[] = ['compose', 'navigation', 'actions', 'selection']

/**
 * Turns a binding table into grouped, localized cheat-sheet data. Groups keep
 * a fixed order and vanish when empty; bindings sharing a descKey (e.g.
 * outlook's Delete and Ctrl+D → trash) merge into one row.
 */
export function cheatSheetGroups(bindings: Binding[], platform: ShortcutPlatform, t: TFunction): CheatSheetGroup[] {
  const groups: CheatSheetGroup[] = []
  for (const group of GROUP_ORDER) {
    const rows: CheatSheetRow[] = []
    for (const b of bindings) {
      if (b.group !== group) continue
      // A binding whose chord is reserved on this platform can never fire
      // there (e.g. Ctrl+Q off windows) — showing it would advertise a key
      // that quits the app instead.
      const chords = Array.isArray(b.keys) ? b.keys : [b.keys]
      if (chords.some((c) => isReservedChord(c, platform))) continue
      const formatted = formatKeys(b.keys, platform, t)
      const existing = rows.find((r) => r.descKey === b.descKey)
      if (existing) existing.keys += ' / ' + formatted
      else rows.push({ descKey: b.descKey, keys: formatted })
    }
    if (rows.length > 0) groups.push({ group, labelKey: GROUP_LABEL_KEYS[group], rows })
  }
  return groups
}

export interface ChordEventInput {
  key: string
  shiftKey: boolean
  ctrlKey: boolean
  metaKey: boolean
  altKey: boolean
}

/** Build the stored chord from a keydown snapshot. ctrl ≡ Ctrl-or-Meta; shift
 *  recorded only when held. Alt is intentionally dropped (never a chord). */
export function chordFromEvent(e: ChordEventInput): KeyChord {
  const chord: KeyChord = { key: e.key }
  if (e.shiftKey) chord.shift = true
  if (e.ctrlKey || e.metaKey) chord.ctrl = true
  return chord
}

/**
 * Reject chords the router would never fire, so the editor can't persist a
 * dead key: modifier-only presses, alt chords (never claimed), reserved chords
 * (Ctrl+W always; Ctrl/Cmd+Q off Windows), and — in the gmail scheme only —
 * any ctrl/meta chord (scheme policy). reasonKey is an i18n key.
 */
export function validateChord(
  e: ChordEventInput,
  scheme: ShortcutScheme,
  platform: ShortcutPlatform,
): { ok: true } | { ok: false; reasonKey: string } {
  if (MODIFIER_KEYS.has(e.key)) return { ok: false, reasonKey: 'shortcutEditor.invalid.modifierOnly' }
  if (e.altKey) return { ok: false, reasonKey: 'shortcutEditor.invalid.alt' }
  const chord = chordFromEvent(e)
  if (isReservedChord(chord, platform)) return { ok: false, reasonKey: 'shortcutEditor.invalid.reserved' }
  if (scheme === 'gmail' && chord.ctrl) return { ok: false, reasonKey: 'shortcutEditor.invalid.gmailChord' }
  return { ok: true }
}

function keysEqual(a: KeyChord | [KeyChord, KeyChord], b: KeyChord | [KeyChord, KeyChord]): boolean {
  const aSeq = Array.isArray(a)
  const bSeq = Array.isArray(b)
  if (aSeq !== bSeq) return false
  if (aSeq && bSeq) return sameChord(a[0], b[0]) && sameChord(a[1], b[1])
  return sameChord(a as KeyChord, b as KeyChord)
}

/**
 * True when `keys` would overlap a two-key sequence such that the router (which
 * matches sequence prefixes before single chords) silently never fires one of
 * the two bindings: a single chord equal to some binding's sequence-prefix
 * chord, or a sequence whose first chord equals some single binding's chord.
 * Two sequences that merely share a prefix are fine and not flagged. Ignores
 * exceptAction.
 */
export function hasPrefixCollision(
  effective: Binding[],
  keys: KeyChord | [KeyChord, KeyChord],
  exceptAction: ShortcutAction,
): boolean {
  const candSeq = Array.isArray(keys)
  for (const b of effective) {
    if (b.action === exceptAction) continue
    const bSeq = Array.isArray(b.keys)
    if (!candSeq && bSeq && sameChord((b.keys as [KeyChord, KeyChord])[0], keys as KeyChord)) return true
    if (candSeq && !bSeq && sameChord(b.keys as KeyChord, (keys as [KeyChord, KeyChord])[0])) return true
  }
  return false
}

/** Distinct other actions in the effective table bound to `keys` (single vs
 *  single, or sequence vs sequence). Ignores exceptAction. Disabled actions
 *  are already absent from `effective`, so they never conflict. */
export function findConflicts(
  effective: Binding[],
  keys: KeyChord | [KeyChord, KeyChord],
  exceptAction: ShortcutAction,
): ShortcutAction[] {
  const out: ShortcutAction[] = []
  for (const b of effective) {
    if (b.action === exceptAction) continue
    if (keysEqual(b.keys, keys) && !out.includes(b.action)) out.push(b.action)
  }
  return out
}

// ---------------------------------------------------------------------------
// Customization modal row model (pure; the modal component just renders this).

export interface EditableRow {
  action: ShortcutAction
  descKey: string
  /** Formatted key label; '' when disabled. */
  keys: string
  disabled: boolean
  /** The action has any override entry (drives the per-row Reset affordance). */
  overridden: boolean
}

export interface EditableGroup {
  group: BindingGroup
  labelKey: string
  rows: EditableRow[]
}

/**
 * One editable row per action of the active scheme, grouped in fixed order.
 * Built from the DEFAULT table (not applyOverrides output) so a disabled action
 * still appears and can be re-enabled. For a non-overridden action the row shows
 * its first default binding's key; a rebind shows the override key; a disable
 * shows an empty key with disabled=true.
 */
export function editableShortcutRows(
  scheme: ShortcutScheme,
  overrides: SchemeOverrides,
  platform: ShortcutPlatform,
  t: TFunction,
): EditableGroup[] {
  const defaults = bindingsForScheme(scheme)
  const groups: EditableGroup[] = []
  for (const group of GROUP_ORDER) {
    const rows: EditableRow[] = []
    const seen = new Set<ShortcutAction>()
    for (const b of defaults) {
      if (b.group !== group) continue
      if (seen.has(b.action)) continue
      seen.add(b.action)
      const ov = overrides[b.action]
      if (ov === undefined) {
        rows.push({ action: b.action, descKey: b.descKey, keys: formatKeys(b.keys, platform, t), disabled: false, overridden: false })
      } else if (ov.keys === null) {
        rows.push({ action: b.action, descKey: b.descKey, keys: '', disabled: true, overridden: true })
      } else {
        rows.push({ action: b.action, descKey: b.descKey, keys: formatKeys(ov.keys, platform, t), disabled: false, overridden: true })
      }
    }
    if (rows.length > 0) groups.push({ group, labelKey: GROUP_LABEL_KEYS[group], rows })
  }
  return groups
}
