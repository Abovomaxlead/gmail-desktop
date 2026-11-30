/**
 * Pure keyboard-shortcut types shared across main/renderer: the catalog of
 * shortcut actions, key-chord representation, and the per-scheme (gmail vs
 * outlook) user override map. Lives in shared/ (not the renderer engine) so
 * shared/settings.ts can type the persisted override map without importing
 * up into the renderer.
 */

export type ShortcutAction =
  | 'compose'
  | 'focusSearch'
  | 'nextThread'
  | 'prevThread'
  | 'archive'
  | 'trash'
  | 'reply'
  | 'toggleStar'
  | 'closeThread'
  | 'clearSearch'
  | 'openCheatSheet'
  | 'replyAll'
  | 'forward'
  | 'gotoInbox'
  | 'gotoStarred'
  | 'gotoSnoozed'
  | 'gotoSent'
  | 'gotoDrafts'
  | 'gotoAll'
  | 'selectThread'
  | 'selectAll'
  | 'selectNone'
  | 'selectRead'
  | 'selectUnread'
  | 'markRead'
  | 'markUnread'
  | 'snooze'
  | 'undo'
  | 'openLabels'
  | 'archiveAndPrev'
  | 'archiveAndNext'
  | 'reportSpam'
  | 'mute'
  | 'markImportant'
  | 'markNotImportant'
  | 'deleteForever'
  | 'moveTo'
  | 'print'
  | 'syncNow'

/**
 * ctrl means CmdOrCtrl (e.ctrlKey || e.metaKey). Matching is on the PRODUCED
 * character (layout independence), so shift is only compared when a chord
 * declares it.
 */
export type KeyChord = { key: string; shift?: boolean; ctrl?: boolean }

/** A single action's user override: a rebound key, or explicitly disabled. */
export type ShortcutOverride = { keys: KeyChord | [KeyChord, KeyChord] } | { keys: null }

/** Per-action override map for one scheme. Absent action = scheme default. */
export type SchemeOverrides = Partial<Record<ShortcutAction, ShortcutOverride>>

/** Per-scheme override maps. Literal keys (not ShortcutScheme) to avoid a
 *  shared/settings.ts import cycle. */
export type ShortcutOverrides = {
  gmail: SchemeOverrides
  outlook: SchemeOverrides
}
