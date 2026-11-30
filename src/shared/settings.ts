/**
 * The app's persisted user-settings shape (Settings interface, DEFAULT_SETTINGS),
 * plus the small pure helpers that depend on it: accent color palette,
 * thread-list density padding, and the compose-signature append/fallback
 * logic (appendSignature, resolveSignature) used by both the General-tab
 * editor and compose seeding.
 */
import type { ThemeSetting } from './theme'
import type { ShortcutOverrides } from './shortcuts'

export type Density = 'comfortable' | 'compact'
export type AccentName = 'blue' | 'red' | 'green' | 'purple'
// --- inbox customization (round 1) ---
// Global UI zoom, applied as CSS `zoom` on the app shell.
export type UiScale = 90 | 100 | 110 | 125
// Where the reading pane sits relative to the thread list.
export type PaneLayout = 'right' | 'bottom' | 'off'
// Coarse width presets for the thread-list column and the sidebar.
export type PanelWidth = 'narrow' | 'normal' | 'wide'
// Reader content measure: capped to a readable width or the full pane.
export type ReaderWidth = 'comfortable' | 'full'
// Where a message's attachment chips sit relative to its body in the reader.
export type AttachmentsPosition = 'top' | 'bottom'
// How the inbox is ordered/sectioned. The three non-default types float a
// priority group to the top (server-sorted) and render it as its own section.
export type InboxType = 'default' | 'unread' | 'starred' | 'important'
export type NotifClick = 'open' | 'focus'
// Seconds the outbox holds a sent message before it actually leaves (undo send).
export type UndoSendSeconds = 5 | 10 | 20 | 30
// Threads shown per page in the paginated inbox/label views.
export type PageSize = 25 | 50 | 100
// The app's own UI language (renderer i18n). Distinct from the per-account
// Gmail server display language edited on the General tab.
export type AppLanguage = 'en' | 'nl'

// Which keyboard-shortcut vocabulary the app speaks: Gmail-style single keys
// or classic-Outlook chords. The Settings field itself lands with the wiring
// (shortcut-schemes Wave 1, Task 4).
export type ShortcutScheme = 'gmail' | 'outlook'

export interface QuietHours {
  enabled: boolean
  start: string
  end: string
}

export interface Settings {
  density: Density
  paneRight: boolean
  shortcuts: boolean
  accent: AccentName
  signature: string
  theme: ThemeSetting
  dnd: boolean
  quietHours: QuietHours
  // Notify for Gmail's marketing/social categories (Promotions, Social). Off by
  // default so only regular mail pops up.
  notifyMarketing: boolean
  sidebarCollapsed: boolean
  autoStart: boolean
  // Load remote images in opened messages automatically, bypassing the
  // per-sender allowlist. When false, images stay blocked until the sender is
  // trusted via the reader's "Load remote images" button.
  autoLoadImages: boolean
  notifClick: NotifClick
  undoSendSeconds: UndoSendSeconds
  pageSize: PageSize
  appLanguage: AppLanguage
  shortcutScheme: ShortcutScheme
  shortcutOverrides: ShortcutOverrides
  // --- inbox customization (round 1) ---
  uiScale: UiScale
  paneLayout: PaneLayout
  listWidth: PanelWidth
  sidebarWidth: PanelWidth
  readerWidth: ReaderWidth
  // Attachment chips above the message body ('top', the default) or after it
  // ('bottom', the pre-setting behavior). Applies per message in the reader.
  attachmentsPosition: AttachmentsPosition
  // System-folder view keys hidden from the sidebar (see SYSTEM_VIEWS).
  hiddenSystemViews: string[]
  // Row density for the sidebar (system views + labels), independent of the
  // thread-list `density`.
  sidebarDensity: Density
  // How the inbox is ordered/sectioned.
  inboxType: InboxType
}

// Global (not per-account) defaults. Binding controller values.
export const DEFAULT_SETTINGS: Settings = {
  density: 'comfortable',
  paneRight: true,
  shortcuts: true,
  accent: 'blue',
  signature: '',
  theme: 'system',
  dnd: false,
  quietHours: { enabled: false, start: '22:00', end: '08:00' },
  notifyMarketing: false,
  sidebarCollapsed: false,
  autoStart: false,
  autoLoadImages: true,
  notifClick: 'open',
  undoSendSeconds: 10,
  pageSize: 50,
  appLanguage: 'en',
  shortcutScheme: 'gmail',
  shortcutOverrides: { gmail: {}, outlook: {} },
  // Round-1 customization defaults preserve the current look (all opt-in).
  uiScale: 100,
  paneLayout: 'right',
  listWidth: 'normal',
  sidebarWidth: 'normal',
  readerWidth: 'full',
  // Deliberately NOT behavior-preserving: attachments now lead the message.
  attachmentsPosition: 'top',
  hiddenSystemViews: [],
  sidebarDensity: 'comfortable',
  inboxType: 'default',
}

// Design accent palette. Applied to the --accent custom property (Task 1).
export const ACCENT_COLORS: Record<AccentName, string> = {
  blue: '#0b57d0',
  red: '#d93025',
  green: '#188038',
  purple: '#8430ce',
}

// The single thread-list row-padding mapping (design m.pad).
export function densityPadding(density: Density): string {
  return density === 'compact' ? '6px 12px' : '10px 16px'
}

// --- inbox customization (round 1) mapping helpers ---

// Thread-list column width preset → CSS grid-template-columns (list + reader).
export function listColumnsTemplate(width: PanelWidth): string {
  const track =
    width === 'narrow' ? 'minmax(300px,340px)' : width === 'wide' ? 'minmax(420px,520px)' : 'minmax(340px,420px)'
  return `${track} 1fr`
}

// Sidebar width preset → pixels (collapsed state is handled separately).
export function sidebarWidthPx(width: PanelWidth): number {
  return width === 'narrow' ? 208 : width === 'wide' ? 304 : 256
}

// Reader measure → max-width for the message content, or undefined for full width.
export function readerMaxWidth(width: ReaderWidth): string | undefined {
  return width === 'comfortable' ? '720px' : undefined
}

// Attachment placement → does the chip list render before the message body?
export function attachmentsAbove(position: AttachmentsPosition): boolean {
  return position === 'top'
}

// UI scale percentage → CSS `zoom` factor.
export function uiZoom(scale: UiScale): number {
  return scale / 100
}

// Filter an ordered list of system-view keys, dropping the hidden ones while
// preserving order.
export function visibleSystemViews(allKeys: string[], hidden: string[]): string[] {
  const hiddenSet = new Set(hidden)
  return allKeys.filter((k) => !hiddenSet.has(k))
}

// Standard signature separator: two blank lines, "-- ", newline (RFC 3676).
export const SIGNATURE_SEPARATOR = '\n\n-- \n'

/**
 * Append a signature to a brand-new compose body only. An empty (or
 * whitespace-only) signature yields no suffix — the body is returned unchanged.
 */
export function appendSignature(body: string, signature: string): string {
  if (!signature.trim()) return body
  return body + SIGNATURE_SEPARATOR + signature
}

// Where a resolved signature came from — drives the editor's status label
// ("local only — reconnect to sync with Gmail" for 'legacy').
export type SignatureSource = 'server' | 'cache' | 'legacy'

export interface SignatureResolution {
  value: string
  source: SignatureSource
}

/**
 * The signature fallback ladder (design Decision 4). The Gmail sendAs value is
 * the source of truth; when it is unavailable (scope insufficient / not loaded)
 * `server` is null and we fall back to the per-account cache, then to the
 * legacy global signature. An empty STRING is a real value ("no signature")
 * and wins over the fallbacks; only `null` means "no server / no cache".
 * Used both by the General-tab editor (all three rungs) and by compose seeding
 * (server omitted → cache ?? legacy).
 */
export function resolveSignature(input: {
  server: string | null
  cache: string | null
  legacy: string
}): SignatureResolution {
  if (input.server !== null) return { value: input.server, source: 'server' }
  if (input.cache !== null) return { value: input.cache, source: 'cache' }
  return { value: input.legacy, source: 'legacy' }
}
