/**
 * Typed IPC bridge between the renderer and the main process. Declares the
 * `window.gmailNative` preload surface, wraps its `invoke`/event-subscription
 * calls in typed helpers, and exposes the single `api` object the rest of the
 * renderer uses for every backend operation (accounts, threads, labels,
 * compose/outbox, drafts, snoozes, settings, Gmail settings parity). This is
 * the renderer's only channel to the backend — it never talks to Google directly.
 */

import type {
  AccountRow,
  BulkAction,
  BulkModifyResult,
  ComposePayload,
  ComposeSeed,
  ComposeTemplate,
  ContactSuggestion,
  DirectoryPerson,
  DraftRow,
  LabelRow,
  MessageRow,
  OutboxRow,
  Pane,
  ReconnectResult,
  SnoozedThread,
  StoreChangedEvent,
  ThreadPage,
  ThreadRow,
  TransferRow,
  ViewCounts,
  AutoForwardingStatus,
  DriveFile,
  FilterRow,
  FilterSpec,
  Interval,
  ScopeError,
  SettingsScopeState,
  Unavailable,
  VacationSettings,
} from '../../shared/types'
import type { InboxType, Settings } from '../../shared/settings'
import type { NotifySoundId } from '../../shared/sound'
import type { SendAsAlias } from '../../shared/sendAs'

// A settings IPC result is either the value or a typed scope error when the
// account's token lacks gmail.settings.basic (reconnect banner in the UI).
type SettingsResult<T> = T | ScopeError

/**
 * What a thread mutation reports back. `queued: true` means the change is
 * applied locally but has not reached Gmail yet (the machine is offline or
 * Google is throttling) and the sync loop will replay it.
 */
export interface Queued {
  queued: boolean
}

// True when a thread mutation's result says it is waiting to reach Gmail.
export function wasQueued(result: unknown): boolean {
  return typeof result === 'object' && result !== null && (result as { queued?: unknown }).queued === true
}

declare global {
  interface Window {
    gmailNative: {
      invoke: (channel: string, ...args: unknown[]) => Promise<unknown>
      onStoreChanged: (cb: (ev: StoreChangedEvent) => void) => () => void
      onOpenThread: (cb: (p: { accountId: number; threadId: string }) => void) => () => void
      onNotificationSound: (cb: (id: string) => void) => () => void
      onPaneChanged: (cb: (pane: Pane) => void) => () => void
      onPaneFallback: (cb: (pane: Pane, url: string, message: string) => void) => () => void
      onMailtoSeed: (cb: (seed: ComposeSeed) => void) => () => void
      onTransferDone: (cb: (p: { subject: string; targetEmail: string }) => void) => () => void
    }
  }
}

const invoke = <T>(channel: string, ...args: unknown[]): Promise<T> =>
  window.gmailNative.invoke(channel, ...args) as Promise<T>

export const onStoreChanged = (cb: (ev: StoreChangedEvent) => void): (() => void) =>
  window.gmailNative.onStoreChanged(cb)

export const onOpenThread = (cb: (p: { accountId: number; threadId: string }) => void): (() => void) =>
  window.gmailNative.onOpenThread(cb)

export const onNotificationSound = (cb: (id: NotifySoundId) => void): (() => void) =>
  window.gmailNative.onNotificationSound((id) => cb(id as NotifySoundId))

export const onPaneChanged = (cb: (pane: Pane) => void): (() => void) =>
  window.gmailNative.onPaneChanged(cb)
export const onPaneFallback = (cb: (pane: Pane, url: string, message: string) => void): (() => void) =>
  window.gmailNative.onPaneFallback(cb)
export const onMailtoSeed = (cb: (seed: ComposeSeed) => void): (() => void) =>
  window.gmailNative.onMailtoSeed(cb)
export const onTransferDone = (cb: (p: { subject: string; targetEmail: string }) => void): (() => void) =>
  window.gmailNative.onTransferDone(cb)

export const api = {
  listAccounts: () => invoke<AccountRow[]>('accounts:list'),
  addAccount: () => invoke<AccountRow>('accounts:add'),
  // Reconnects one specific account (login_hint + verified). Resolves with a
  // ReconnectResult instead of throwing, so the caller can tell "you signed in
  // as the wrong account" apart from a genuine failure.
  reconnectAccount: (accountId: number) => invoke<ReconnectResult>('accounts:reconnect', accountId),
  refreshInbox: (accountId: number) => invoke<void>('inbox:refresh', accountId),
  listThreads: (accountId: number, offset = 0, limit?: number, sort: InboxType = 'default') =>
    invoke<ThreadPage>('threads:list', accountId, offset, limit, sort),
  listLabels: (accountId: number) => invoke<LabelRow[]>('labels:list', accountId),
  listThreadsByLabel: (accountId: number, labelId: string, offset = 0, limit?: number) =>
    invoke<ThreadPage>('threads:listByLabel', accountId, labelId, offset, limit),
  refreshLabel: (accountId: number, labelId: string) => invoke<void>('label:refresh', accountId, labelId),
  // `limit` keeps the search dropdown to a handful of rows; the full search view
  // leaves it at the store default.
  searchLocal: (accountId: number, query: string, limit?: number) =>
    invoke<ThreadRow[]>('search:local', accountId, query, limit),
  // Pages through Gmail's results; `capped` is true when more matches exist than
  // one search is willing to fetch.
  searchRemote: (accountId: number, query: string) =>
    invoke<{ threads: ThreadRow[]; capped: boolean }>('search:remote', accountId, query),
  openThread: (accountId: number, threadId: string) =>
    invoke<{ thread: ThreadRow; messages: MessageRow[] }>('thread:open', accountId, threadId),
  getAttachment: (accountId: number, messageId: string, attachmentId: string) =>
    invoke<string>('attachment:get', accountId, messageId, attachmentId),
  isImageAllowed: (accountId: number, senderEmail: string) => invoke<boolean>('images:isAllowed', accountId, senderEmail),
  allowImages: (accountId: number, senderEmail: string) => invoke<void>('images:allow', accountId, senderEmail),
  archiveThread: (accountId: number, threadId: string) => invoke<Queued>('thread:archive', accountId, threadId),
  trashThread: (accountId: number, threadId: string) => invoke<Queued>('thread:trash', accountId, threadId),
  // Undo of trashThread: Gmail's untrash endpoint, then the thread is re-read
  // into the local store (trashing deleted its rows).
  untrashThread: (accountId: number, threadId: string) => invoke<void>('thread:untrash', accountId, threadId),
  setThreadRead: (accountId: number, threadId: string, read: boolean) =>
    invoke<Queued>('thread:setRead', accountId, threadId, read),
  bulkModify: (accountId: number, threadIds: string[], action: BulkAction) =>
    invoke<BulkModifyResult>('threads:bulkModify', accountId, threadIds, action),
  setThreadLabels: (accountId: number, threadId: string, add: string[], remove: string[]) =>
    invoke<Queued>('thread:setLabels', accountId, threadId, add, remove),
  setThreadStarred: (accountId: number, threadId: string, starred: boolean) =>
    invoke<Queued>('thread:setStarred', accountId, threadId, starred),
  reportSpam: (accountId: number, threadId: string) => invoke<Queued>('thread:reportSpam', accountId, threadId),
  muteThread: (accountId: number, threadId: string) => invoke<Queued>('thread:mute', accountId, threadId),
  setThreadImportant: (accountId: number, threadId: string, important: boolean) =>
    invoke<Queued>('thread:setImportant', accountId, threadId, important),
  printThread: (html: string) => invoke<void>('thread:print', html),
  moveThread: (accountId: number, threadId: string, target: string, removeLabel: string | null) =>
    invoke<Queued>('thread:move', accountId, threadId, target, removeLabel),
  createLabel: (accountId: number, name: string, colorBg?: string, colorText?: string) =>
    invoke<void>('label:create', accountId, name, colorBg, colorText),
  updateLabel: (accountId: number, labelId: string, name: string, colorBg?: string, colorText?: string) =>
    invoke<void>('label:update', accountId, labelId, name, colorBg, colorText),
  updateLabelVisibility: (
    accountId: number,
    labelId: string,
    labelListVisibility: 'labelShow' | 'labelShowIfUnread' | 'labelHide',
    messageListVisibility: 'show' | 'hide',
  ) => invoke<void>('label:setVisibility', accountId, labelId, labelListVisibility, messageListVisibility),
  deleteLabel: (accountId: number, labelId: string) => invoke<void>('label:delete', accountId, labelId),
  suggestContacts: (accountId: number, query: string) =>
    invoke<ContactSuggestion[]>('contacts:suggest', accountId, query),
  // Directory autocomplete sibling of suggestContacts. The main process
  // already degrades every failure to [] — callers still .catch() so an
  // IPC-level failure can't take local suggestions down with it.
  searchDirectory: (accountId: number, query: string) =>
    invoke<DirectoryPerson[]>('contacts:searchDirectory', accountId, query),
  // Resolves a directory contact's photo URL to a data: URL for display, or
  // null if it can't be fetched/isn't allowed — callers show the
  // hashColor-initials fallback in that case, never a broken image.
  avatarGet: (accountId: number, url: string) => invoke<string | null>('avatar:get', accountId, url),
  send: (accountId: number, payload: ComposePayload) => invoke<void>('compose:send', accountId, payload),
  listOutbox: (accountId: number) => invoke<OutboxRow[]>('outbox:list', accountId),
  retryOutbox: (accountId: number, id: number) => invoke<void>('outbox:retry', accountId, id),
  cancelOutbox: (accountId: number, id: number) => invoke<ComposePayload | null>('outbox:cancel', accountId, id),
  discardOutbox: (accountId: number, id: number) => invoke<void>('outbox:discard', accountId, id),
  unreadCounts: () => invoke<Record<number, number>>('unread:counts'),
  viewCounts: (accountId: number) => invoke<ViewCounts>('views:counts', accountId),
  syncStatus: (accountId: number) =>
    invoke<{ backfillDone: boolean; pendingActions: number }>('sync:status', accountId),
  syncNow: () => invoke<void>('sync:now'),
  setBadge: (count: number, dataUrl: string | null) => invoke<void>('badge:set', count, dataUrl),
  setMuted: (accountId: number, muted: boolean) => invoke<void>('accounts:setMuted', accountId, muted),
  setAccountColor: (accountId: number, color: string | null) => invoke<void>('accounts:setColor', accountId, color),
  setAccountBadgeEnabled: (accountId: number, enabled: boolean) =>
    invoke<void>('accounts:setBadgeEnabled', accountId, enabled),
  setNotifySound: (accountId: number, sound: NotifySoundId) =>
    invoke<void>('accounts:setNotifySound', accountId, sound),
  removeAccount: (accountId: number) => invoke<void>('accounts:remove', accountId),
  reorderAccounts: (orderedIds: number[]) => invoke<void>('accounts:reorder', orderedIds),
  transferThread: (sourceAccountId: number, threadId: string, targetAccountId: number) =>
    invoke<void>('thread:transfer', sourceAccountId, threadId, targetAccountId),
  listTransfers: () => invoke<TransferRow[]>('transfers:list'),
  retryTransfer: (id: number) => invoke<void>('transfers:retry', id),
  discardTransfer: (id: number) => invoke<void>('transfers:discard', id),
  previewLabelCopy: (sourceAccountId: number, labelId: string, targetAccountId: number) =>
    invoke<{ total: number; toImport: number; toApply: number; skipped: number }>('label:copyToAccount:preview', sourceAccountId, labelId, targetAccountId),
  startLabelCopy: (sourceAccountId: number, labelId: string, labelName: string, targetAccountId: number) =>
    invoke<{ enqueued: number }>('label:copyToAccount:start', sourceAccountId, labelId, labelName, targetAccountId),
  saveDraft: (accountId: number, draftId: string | null, payload: ComposePayload) =>
    invoke<string>('draft:save', accountId, draftId, payload),
  listDrafts: (accountId: number) => invoke<DraftRow[]>('drafts:list', accountId),
  refreshDrafts: (accountId: number) => invoke<void>('drafts:refresh', accountId),
  discardDraft: (accountId: number, draftId: string) => invoke<void>('draft:discard', accountId, draftId),
  snoozeThread: (accountId: number, threadId: string, wakeAt: number) =>
    invoke<void>('thread:snooze', accountId, threadId, wakeAt),
  unsnoozeThread: (accountId: number, threadId: string) => invoke<void>('thread:unsnooze', accountId, threadId),
  listSnoozed: (accountId: number) => invoke<SnoozedThread[]>('snoozes:list', accountId),
  getSettings: () => invoke<Settings>('settings:get'),
  setSettings: (partial: Partial<Settings>) => invoke<Settings>('settings:set', partial),
  listTemplates: () => invoke<ComposeTemplate[]>('templates:list'),
  createTemplate: (name: string, html: string) => invoke<ComposeTemplate>('templates:create', name, html),
  renameTemplate: (id: number, name: string) => invoke<void>('templates:rename', id, name),
  deleteTemplate: (id: number) => invoke<void>('templates:delete', id),
  setPane: (pane: Pane) => invoke<{ ok: true }>('shell:setPane', pane),
  openExternal: (url: string) => invoke<{ ok: boolean }>('shell:openExternal', url),
  getDefaultMailApp: () => invoke<boolean>('app:defaultMail:get'),
  setDefaultMailApp: () => invoke<boolean>('app:defaultMail:set'),
  // Gmail settings parity (Task 1). server-first; results carry { scopeError }
  // when the account needs to reconnect for gmail.settings.basic.
  gmailSettingsScopeState: (accountId: number) =>
    invoke<SettingsScopeState>('gmailSettings:scopeState', accountId),
  getVacation: (accountId: number) => invoke<SettingsResult<VacationSettings>>('gmailSettings:getVacation', accountId),
  setVacation: (accountId: number, v: VacationSettings) =>
    invoke<SettingsResult<VacationSettings>>('gmailSettings:setVacation', accountId, v),
  getSignature: (accountId: number) =>
    invoke<SettingsResult<string> | Unavailable>('gmailSettings:getSignature', accountId),
  setSignature: (accountId: number, html: string) =>
    invoke<SettingsResult<string> | Unavailable>('gmailSettings:setSignature', accountId, html),
  getSignatureCache: (accountId: number) => invoke<string | null>('gmailSettings:getSignatureCache', accountId),
  // Send-as aliases. listSendAs refreshes from Gmail and rewrites the cache;
  // getSendAsCache is the instant/offline read the composer opens from.
  listSendAs: (accountId: number) => invoke<SettingsResult<SendAsAlias[]>>('gmailSettings:listSendAs', accountId),
  getSendAsCache: (accountId: number) => invoke<SendAsAlias[]>('gmailSettings:getSendAsCache', accountId),
  listFilters: (accountId: number) => invoke<SettingsResult<FilterRow[]>>('gmailSettings:listFilters', accountId),
  createFilter: (accountId: number, spec: FilterSpec) =>
    invoke<SettingsResult<FilterRow>>('gmailSettings:createFilter', accountId, spec),
  deleteFilter: (accountId: number, id: string) =>
    invoke<SettingsResult<{ ok: true }>>('gmailSettings:deleteFilter', accountId, id),
  getImap: (accountId: number) => invoke<SettingsResult<boolean>>('gmailSettings:getImap', accountId),
  setImap: (accountId: number, enabled: boolean) =>
    invoke<SettingsResult<boolean>>('gmailSettings:setImap', accountId, enabled),
  getPop: (accountId: number) => invoke<SettingsResult<boolean>>('gmailSettings:getPop', accountId),
  setPop: (accountId: number, enabled: boolean) =>
    invoke<SettingsResult<boolean>>('gmailSettings:setPop', accountId, enabled),
  getLanguage: (accountId: number) => invoke<SettingsResult<string>>('gmailSettings:getLanguage', accountId),
  setLanguage: (accountId: number, displayLanguage: string) =>
    invoke<SettingsResult<string>>('gmailSettings:setLanguage', accountId, displayLanguage),
  getAutoForwarding: (accountId: number) =>
    invoke<SettingsResult<AutoForwardingStatus>>('gmailSettings:getAutoForwarding', accountId),
  // Compose "insert from Drive" picker (Task 6 backend; Task 7 owns the UI).
  // Read-only; results carry { scopeError } when the account needs to
  // reconnect for drive.metadata.readonly.
  driveListRecent: (accountId: number) => invoke<DriveFile[] | ScopeError>('drive:listRecent', accountId),
  driveSearch: (accountId: number, query: string) =>
    invoke<DriveFile[] | ScopeError>('drive:search', accountId, query),
  driveListFolder: (accountId: number, parentId: string) =>
    invoke<DriveFile[] | ScopeError>('drive:listFolder', accountId, parentId),
  driveListSharedWithMe: (accountId: number) =>
    invoke<DriveFile[] | ScopeError>('drive:listSharedWithMe', accountId),
  driveListSharedDriveFolders: (accountId: number) =>
    invoke<DriveFile[] | ScopeError>('drive:listSharedDriveFolders', accountId),
  driveListInDrive: (accountId: number, driveId: string, parentId?: string) =>
    invoke<DriveFile[] | ScopeError>('drive:listInDrive', accountId, driveId, parentId),
  // Compose "propose times" free/busy lookup (Task 8 backend; the picker UI is
  // a later dispatch). Read-only; results carry { scopeError } when the
  // account needs to reconnect for calendar.readonly.
  calendarOpenSlots: (accountId: number) => invoke<Interval[] | ScopeError>('calendar:openSlots', accountId),
}
