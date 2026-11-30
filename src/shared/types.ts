/**
 * Central shared type definitions for the app's core domain data
 * (accounts, threads, messages, labels, drafts, outbox, transfers) and
 * Gmail-settings-parity shapes (vacation, filters, auto-forwarding, contact
 * suggestions) exchanged between the main process and the renderer over IPC,
 * plus a few small layout/pagination constants and pure helpers (clampPage).
 */
import type { NotifySoundId } from './sound'

// Page size for offset pagination over listThreads/listThreadsByLabel
// (Task 3c). Shared so the renderer's "X–Y of Z" math and prev/next bounds
// match exactly what the main-process store queries paginate by.
export const THREADS_PAGE_SIZE = 50

// Fixed width (px) of the left app rail (Shell Task 2). Task 3 consumes this
// to size its own layout around the rail.
export const RAIL_WIDTH = 68

// The app rail's top-level panes (Shell Task 2). 'mail' is the existing
// native app; 'chat'/'meet'/'calendar' are embedded Google-web panes.
export type Pane = 'mail' | 'chat' | 'meet' | 'calendar'

export interface ThreadPage {
  threads: ThreadRow[]
  total: number
}

// Given the page a paginated view is currently holding and the total the
// store just reported (which can shrink out from under a held offset after
// a bulk action), return the page that should actually be shown: the same
// page if its offset still lands inside `total`, otherwise the last
// non-empty page, or 0 when the view is empty. Pure and idempotent —
// clamping an already-clamped page is a no-op, which is what keeps a
// clamp-triggered reload from re-triggering another clamp.
export function clampPage(page: number, total: number, pageSize: number): number {
  if (total <= 0) return 0
  const lastPage = Math.ceil(total / pageSize) - 1
  const p = Math.max(0, page)
  return p > lastPage ? lastPage : p
}

export interface AccountRow {
  id: number
  email: string
  connectionState: 'connected' | 'reconnect_needed'
  notificationsMuted: boolean
  // Optional per-account avatar color override (Task 7). null = default
  // behavior — the active account's header avatar keeps its existing accent
  // color (AccountSwitcher) / hash-colored (sender avatars are unaffected —
  // those never use this field).
  color: string | null
  // Excludes the account from the aggregate header badge when false. Its
  // own per-account unread number still shows in the account-switcher menu.
  badgeEnabled: boolean
  // Per-account notification sound. 'none' = silent. Synthesized in the
  // renderer (Web Audio); see src/renderer/src/lib/sound.ts.
  notifySound: NotifySoundId
}

/**
 * Outcome of a targeted account reconnect (`accounts:reconnect`). `wrong_account`
 * means the user signed in as a different address than the one that needed
 * reconnecting — nothing was written, so the broken account stays broken rather
 * than a second account silently appearing.
 */
export type ReconnectResult =
  | { ok: true; email: string }
  | { ok: false; reason: 'wrong_account'; expected: string; actual: string }
  // The account disappeared between the renderer listing it and the click —
  // its own reason rather than a 'failed' carrying English developer text,
  // which would reach the user untranslated through the {error} placeholder.
  | { ok: false; reason: 'unknown_account' }
  // `message` is machine output (Google's error, a timeout) interpolated into a
  // localized template — never translated itself.
  | { ok: false; reason: 'failed'; message: string }

export interface StoreChangedEvent {
  scope: 'accounts' | 'threads' | 'outbox' | 'sync' | 'labels' | 'transfers' | 'drafts' | 'snoozes' | 'settings'
  accountId?: number
}

export interface LabelRow {
  id: string
  name: string
  type: 'system' | 'user'
  color: string | null
  count: number
  unreadCount: number
  labelListVisibility: 'labelShow' | 'labelShowIfUnread' | 'labelHide'
  messageListVisibility: 'show' | 'hide'
}

export interface AttachmentMeta {
  filename: string
  mimeType: string
  sizeBytes: number
  attachmentId: string
}

export interface MessageRow {
  id: string
  threadId: string
  from: string
  to: string
  cc: string
  subject: string
  date: number
  headerDate: number | null
  messageIdHeader: string
  referencesHeader: string
  bodyHtml: string | null
  bodyText: string | null
  attachments: AttachmentMeta[]
  labelIds: string[]
}

export interface ThreadRow {
  id: string
  snippet: string
  subject: string
  participants: string
  lastMessageAt: number
  unread: boolean
  labelIds: string[]
}

export interface SnoozedThread extends ThreadRow {
  wakeAt: number
}

// Per-view thread counts for the sidebar nav rows. `inbox` is an UNREAD
// count (matching the design); every other view is a total thread count.
export interface ViewCounts {
  inbox: number
  starred: number
  important: number
  snoozed: number
  sent: number
  drafts: number
  archive: number
  spam: number
  trash: number
  allmail: number
  social: number
  updates: number
  forums: number
  promotions: number
}

export interface ComposeAttachment {
  filename: string
  mimeType: string
  contentBase64: string
}

export interface ComposeSeed {
  /**
   * The From address the composer should open with, as a bare email. Set when
   * replying to mail that arrived at one of the account's send-as aliases, so the
   * answer leaves from that address (Gmail's behavior). Absent means "the
   * account's default alias".
   */
  from?: string
  to?: string
  cc?: string
  bcc?: string
  subject?: string
  html?: string
  attachments?: ComposeAttachment[]
  threadId?: string
  inReplyTo?: string
  references?: string
  draftId?: string
  /** Labels chosen in the composer, applied after the send is confirmed. */
  labelIds?: string[]
}

export interface ComposePayload {
  from: string
  to: string[]
  cc: string[]
  bcc: string[]
  subject: string
  text: string
  html: string
  attachments: ComposeAttachment[]
  threadId?: string
  inReplyTo?: string
  references?: string
  draftId?: string
  /** Labels chosen in the composer, applied after the send is confirmed. */
  labelIds?: string[]
}

export interface DraftRow {
  draftId: string
  payload: ComposePayload
  updatedAt: number
}

export interface ComposeTemplate {
  id: number
  name: string
  html: string
  createdAt: number
}

export type OutboxState = 'pending' | 'sending' | 'sent' | 'failed'

export interface OutboxRow {
  id: number
  accountId: number
  payload: ComposePayload
  state: OutboxState
  attempts: number
  nextAttemptAt: number
  lastError: string | null
}

export type BulkAction = 'archive' | 'trash' | 'markRead'

export interface BulkModifyResult {
  ok: string[]
  failed: { threadId: string; error: string }[]
}

export interface TransferRow {
  id: number
  sourceAccountId: number
  targetAccountId: number
  messageId: string
  threadSubject: string
  targetLabelId: string
  unread: boolean
  /**
   * 'copy' imports the source message into the target account under targetLabelId.
   * 'label' only adds targetLabelId to a copy that already lives in the target
   * account (targetMessageId, or resolved by Message-ID) — no new mail.
   */
  kind: 'copy' | 'label'
  /** The target-account message id a 'label' row applies to; null until resolved. */
  targetMessageId: string | null
  state: 'pending' | 'copying' | 'done' | 'failed'
  attempts: number
  lastError: string | null
}

// --- Gmail settings parity (app-facing shapes exchanged over gmailSettings:*
// IPC). The main-process settings service maps these to/from the Gmail-native
// users.settings.* shapes; the renderer only ever sees these. ---

// Re-exported from the pure scope module so renderer imports have one home.
export type { SettingsScopeState, ScopeError, Unavailable } from './scope'

// A Drive file as surfaced to the compose "insert from Drive" picker (Task 7).
// Read-only: the app never downloads, uploads, or reshares the underlying
// file — inserting one writes webViewLink into the message body.
export interface DriveFile {
  id: string
  name: string
  mimeType: string
  modifiedTime: string
  webViewLink: string
  iconLink: string
  /** Set only for files living in a shared drive; absent for My Drive items. */
  driveId?: string
  /** Parent folder ids. A shared drive's id doubles as its root folder's id. */
  parents?: string[]
}

export interface VacationSettings {
  enabled: boolean
  subject: string
  bodyPlainText: string
  restrictToContacts: boolean
  // Epoch milliseconds; omitted means "no first/last day bound".
  startTime?: number
  endTime?: number
}

export interface FilterCriteria {
  from?: string
  to?: string
  subject?: string
  query?: string
  negatedQuery?: string
  hasAttachment?: boolean
}

export interface FilterActions {
  addLabelIds: string[]
  removeLabelIds: string[]
}

export interface FilterSpec {
  criteria: FilterCriteria
  actions: FilterActions
}

export interface FilterRow {
  id: string
  criteria: FilterCriteria
  actions: FilterActions
}

export interface AutoForwardingStatus {
  enabled: boolean
  emailAddress?: string
  disposition?: string
}

// A recipient autocomplete suggestion derived from locally synced mail
// (from/to/cc headers). `count` is how often the address appears, `name` the
// most-frequently-seen non-null display name (null if only ever bare).
// photoUrl is always null straight out of the contacts store (mail headers
// carry no photos) — mergeSuggestions fills it in when a directory hit for
// the same address turns up (see DirectoryPerson.photoUrl).
export interface ContactSuggestion {
  email: string
  name: string | null
  count: number
  lastUsedAt: number
  photoUrl: string | null
}

// One organisation-directory hit from the Google People API
// (people:searchDirectoryPeople), mapped in src/main/google/people.ts.
// Deliberately NOT a ContactSuggestion: directory hits carry no local usage
// stats — the renderer merges them BELOW local history via mergeSuggestions.
// photoUrl is the person's Google-hosted profile photo (null when they have
// none, or only Google's default silhouette) — see avatar:get for how it's
// turned into something the renderer can actually render.
export interface DirectoryPerson {
  name: string | null
  email: string
  photoUrl: string | null
}

/** A half-open time range in epoch milliseconds: [start, end). */
export interface Interval {
  start: number
  end: number
}
