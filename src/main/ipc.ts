/**
 * Registers every `ipcMain.handle` bridge between the renderer and the main-process
 * backend: accounts, threads/labels/search, compose/outbox, drafts, snoozes,
 * cross-account transfers, Gmail settings, and app-level settings. Owns the
 * per-account GmailClient/GmailSettingsClient/AccountTokenProvider caches plus the
 * in-memory contact, directory-search, and avatar caches used by autocomplete.
 */

import { app, BrowserWindow, ipcMain, nativeImage } from 'electron'
import type { AppContext } from './context'
import type { StoreChangedEvent } from '../shared/types'
import type { NotifySoundId } from '../shared/sound'
import type { InboxType } from '../shared/settings'
import { listAccounts, removeAccount, reorderAccounts, setBadgeEnabled, setColor, setNotifySound, setNotificationsMuted, upsertAccount } from './store/accounts'
import { runAuthFlow } from './auth/oauth'
import { performReconnect } from './auth/reconnect'
import type { ReconnectResult } from '../shared/types'
import { GmailClient } from './gmail/client'
import { GmailSettingsClient } from './gmail/settings-client'
import { SettingsService } from './gmail/settings-service'
import { isScopeError, isUnavailable, scopeInsufficient } from '../shared/scope'
import type { FilterSpec, VacationSettings } from '../shared/types'
import { DriveClient } from './drive/client'
import { FreeBusyClient, openSlots, workdayWindows } from './calendar/freebusy'
import { AccountTokenProvider } from './auth/token-provider'
import { openThread, refreshInbox, refreshLabelView } from './sync/inbox'
import { runOrQueue } from './sync/offline-actions'
// Single-thread mutations run through runOrQueue (see the `mutate` helper
// below); only untrash still calls sync/actions directly, because undoing a
// trash needs a re-fetch rather than a label write.
import { untrashThreadAction } from './sync/actions'
import { countThreadsByLabel, getMessages, getThread, inboxUnreadCount, listThreads, listThreadsByLabel } from './store/threads'
import { listLabelRows, setLabelVisibility } from './store/labels'
import { getViewCounts } from './store/view-counts'
import { syncLabels } from './sync/labels'
import { allowImages, isImageAllowed } from './store/images'
import { cancelPending, discardOutboxItem, enqueue, listOutbox, retryOutboxItem, undoWindowMs } from './store/outbox'
import { processOutbox } from './sync/sender'
import { searchThreads } from './store/search'
import { parseQuery } from '../shared/search'
import { getSyncState } from './store/sync-state'
import { remoteSearchPaged } from './sync/search-remote'
import type { ComposePayload, ThreadPage, TransferRow } from '../shared/types'
import { THREADS_PAGE_SIZE } from '../shared/types'
import { discardTransfer, enqueueTransfers, forgetTransfersForLabel, listActiveTransfers, planLabelTargets, retryTransfer } from './store/transfers'
import { processTransfers } from './sync/transfer'
import { enumerateLabelMessageIds, previewLabelCopy, resolveTargetLabelId } from './sync/label-copy'
import { gmailLabelColorPair } from '../shared/labelColors'
import { discardDraft, refreshDrafts, saveDraft } from './sync/drafts'
import { listDraftRows } from './store/drafts'
import { snoozeThreadAction, unsnoozeThreadAction } from './sync/snooze'
import { listSnoozedThreads } from './store/snoozes'
import { bulkModify } from './sync/bulk'
import type { BulkAction } from '../shared/types'
import { getSettings, setSettings, getSignatureCache, setSignatureCache } from './store/settings'
import { clearSendAsCache, getSendAsCache, setSendAsCache } from './store/sendas'
import { clearActionsForAccount, countPendingActions } from './store/action-queue'
import { isSendableFrom } from '../shared/sendAs'
import { listTemplates, createTemplate, renameTemplate, deleteTemplate } from './store/compose_templates'
import type { Settings } from '../shared/settings'
import { applyAutoStart } from './autostart'
import type { ContactSuggestion } from '../shared/types'
import { accountEmailById, aggregateContacts, rankSuggestions } from './store/contacts'
import type { DirectoryPerson } from '../shared/types'
import { searchDirectory } from './google/people'
import { fetchAvatarDataUrl } from './google/avatar'

// Recipient-autocomplete cache: the full aggregate over an account's synced
// mail headers is expensive, so it is built once per account and reused across
// keystrokes (only re-ranked, never re-scanned). A 'threads' broadcast marks it
// stale, but no more than once per 60s so heavy sync bursts can't thrash it.
interface ContactCacheEntry {
  email: string
  contacts: ContactSuggestion[]
}
const contactCache = new Map<number, ContactCacheEntry>()
const contactCacheInvalidatedAt = new Map<number, number>()

function invalidateContactCache(accountId: number): void {
  const now = Date.now()
  if (now - (contactCacheInvalidatedAt.get(accountId) ?? 0) < 60_000) return
  contactCacheInvalidatedAt.set(accountId, now)
  contactCache.delete(accountId)
}

// Directory-autocomplete cache: per-account query→result map, 60s TTL, LRU
// capped at 50 entries (Map insertion order; hits re-insert to refresh
// recency). Inline in the IPC layer like contactCache above — but keyed per
// normalized query, since every miss is a network call. `directoryLogged`
// keeps failures to ONE log line per account per session: directory trouble
// (missing scope pre-reconnect, consumer account, People API disabled,
// offline) must stay invisible while composing.
const DIRECTORY_TTL_MS = 60_000
const DIRECTORY_CACHE_MAX = 50
interface DirectoryCacheEntry {
  at: number
  people: DirectoryPerson[]
}
const directoryCache = new Map<number, Map<string, DirectoryCacheEntry>>()
const directoryLogged = new Set<number>()

function evictDirectoryCache(accountId: number): void {
  directoryCache.delete(accountId)
  directoryLogged.delete(accountId)
  evictAvatarCache(accountId)
}

// Avatar-photo cache: per-account URL→data-URL map, LRU capped at 100
// entries (same Map-insertion-order trick as directoryCache above — hits
// re-insert to refresh recency). Evicted alongside the directory cache
// (evictDirectoryCache calls this) since both are per-account, in-memory,
// and equally stale the moment an account is removed or reconnects with a
// fresh token. A cached `null` (photo fetch failed or was disallowed) is
// kept too — no point re-fetching a broken/disallowed URL every keystroke.
const AVATAR_CACHE_MAX = 100
const avatarCache = new Map<number, Map<string, string | null>>()

function evictAvatarCache(accountId: number): void {
  avatarCache.delete(accountId)
}

export function broadcast(ev: StoreChangedEvent): void {
  if (ev.scope === 'threads' && ev.accountId !== undefined) invalidateContactCache(ev.accountId)
  for (const w of BrowserWindow.getAllWindows()) w.webContents.send('store-changed', ev)
}

async function fetchProfileEmail(accessToken: string): Promise<string> {
  const res = await fetch('https://gmail.googleapis.com/gmail/v1/users/me/profile', {
    headers: { Authorization: `Bearer ${accessToken}` },
  })
  if (!res.ok) throw new Error(`profile fetch failed: ${res.status}`)
  return ((await res.json()) as { emailAddress: string }).emailAddress
}

// One AccountTokenProvider per account, shared by the GmailClient and the
// GmailSettingsClient so a single token-refresh timer and cache back both. The
// three maps are keyed by the same accountId and evicted together on remove.
const providers = new Map<number, AccountTokenProvider>()
const clients = new Map<number, GmailClient>()
const settingsClients = new Map<number, GmailSettingsClient>()

export function providerFor(ctx: AppContext, accountId: number): AccountTokenProvider {
  let provider = providers.get(accountId)
  if (!provider) {
    provider = new AccountTokenProvider(ctx.db, accountId, ctx.cfg, ctx.cipher, () =>
      ctx.broadcast({ scope: 'accounts' }),
    )
    providers.set(accountId, provider)
  }
  return provider
}

export function clientFor(ctx: AppContext, accountId: number): GmailClient {
  let client = clients.get(accountId)
  if (!client) {
    client = new GmailClient(providerFor(ctx, accountId))
    clients.set(accountId, client)
  }
  return client
}

// Surfaces a completed cross-account copy to the renderer: a dark toast
// (`shell:transferDone`) plus an immediate refresh of the TARGET inbox so the
// copied message appears locally within seconds instead of waiting for the
// target account's next delta tick. Wired into every processTransfers call.
export function notifyTransferDone(ctx: AppContext, item: TransferRow): void {
  const target = listAccounts(ctx.db).find((a) => a.id === item.targetAccountId)
  for (const w of BrowserWindow.getAllWindows()) {
    w.webContents.send('shell:transferDone', { subject: item.threadSubject, targetEmail: target?.email ?? '' })
  }
  void refreshInbox(ctx.db, item.targetAccountId, clientFor(ctx, item.targetAccountId), () =>
    ctx.broadcast({ scope: 'threads', accountId: item.targetAccountId }),
  ).catch((e) => console.warn('[transfer] refresh target:', e))
}

function settingsClientFor(ctx: AppContext, accountId: number): GmailSettingsClient {
  let client = settingsClients.get(accountId)
  if (!client) {
    client = new GmailSettingsClient(providerFor(ctx, accountId))
    settingsClients.set(accountId, client)
  }
  return client
}

// Drive is read-only (list/search only, Task 6) — a fresh client per call is
// cheap enough that there's no need for the per-account cache the Gmail
// clients use.
function driveFor(ctx: AppContext, accountId: number): DriveClient {
  return new DriveClient(providerFor(ctx, accountId))
}

export function registerIpc(ctx: AppContext): void {
  const settings = new SettingsService((accountId) => settingsClientFor(ctx, accountId))

  ipcMain.handle('accounts:list', () => listAccounts(ctx.db))

  // Also used for one-click reconnect: re-running the flow upserts by email.
  ipcMain.handle('accounts:add', async () => {
    const { refreshToken, accessToken } = await runAuthFlow(ctx.cfg)
    const email = await fetchProfileEmail(accessToken)
    const account = upsertAccount(ctx.db, email, ctx.cipher.encrypt(refreshToken))
    // Reconnect reuses this handler (upsert by email). Any cached token
    // machinery for this account still holds the previously-minted access
    // token — narrower-scoped and valid for up to ~1h — so settings calls would
    // keep 403ing after a successful re-consent. Evict all three caches (mirror
    // accounts:remove) so the next call rebuilds a provider that mints a token
    // from the freshly-stored refresh token.
    clients.delete(account.id)
    settingsClients.delete(account.id)
    providers.delete(account.id)
    evictDirectoryCache(account.id)
    ctx.broadcast({ scope: 'accounts' })
    return account
  })

  // Targeted reconnect for an account Google has disconnected. Unlike
  // accounts:add this passes the account's own address as login_hint and
  // verifies the result, so signing in as somebody else cannot quietly add a
  // second account while the broken one stays broken.
  ipcMain.handle('accounts:reconnect', async (_e, accountId: number): Promise<ReconnectResult> => {
    const account = listAccounts(ctx.db).find((a) => a.id === accountId)
    if (!account) return { ok: false, reason: 'unknown_account' }
    const result = await performReconnect({
      expectedEmail: account.email,
      runFlow: (loginHint) => runAuthFlow(ctx.cfg, loginHint),
      fetchEmail: fetchProfileEmail,
      persist: (email, refreshToken) => {
        const row = upsertAccount(ctx.db, email, ctx.cipher.encrypt(refreshToken))
        // Same eviction as accounts:add: the cached provider still holds the
        // pre-reconnect access token, so drop all four caches and let the next
        // call rebuild from the freshly stored refresh token.
        clients.delete(row.id)
        settingsClients.delete(row.id)
        providers.delete(row.id)
        evictDirectoryCache(row.id)
      },
    })
    if (result.ok) ctx.broadcast({ scope: 'accounts' })
    return result
  })

  ipcMain.handle('inbox:refresh', (_e, accountId: number) =>
    refreshInbox(ctx.db, accountId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    ),
  )

  // Offset pagination (Task 3c), page size 50: the total is the store's
  // labelPredicate-unified thread count for the view — NOT inboxUnreadCount,
  // which stays reserved for the sidebar's unread badge.
  ipcMain.handle(
    'threads:list',
    (_e, accountId: number, offset = 0, limit = THREADS_PAGE_SIZE, sort: InboxType = 'default'): ThreadPage => ({
      threads: listThreads(ctx.db, accountId, limit, offset, sort),
      total: countThreadsByLabel(ctx.db, accountId, 'INBOX'),
    }),
  )

  ipcMain.handle('labels:list', (_e, accountId: number) => listLabelRows(ctx.db, accountId))

  ipcMain.handle('threads:listByLabel', (_e, accountId: number, labelId: string, offset = 0, limit = THREADS_PAGE_SIZE): ThreadPage => ({
    threads: listThreadsByLabel(ctx.db, accountId, labelId, limit, offset),
    total: countThreadsByLabel(ctx.db, accountId, labelId),
  }))

  ipcMain.handle('label:refresh', (_e, accountId: number, labelId: string) =>
    refreshLabelView(ctx.db, accountId, labelId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    ),
  )

  // The account's own address resolves `from:me`/`to:me` (what the dropdown's
  // "From me" chip inserts) against the local store, which matches addresses
  // literally. `limit` is what the search dropdown asks for.
  ipcMain.handle('search:local', (_e, accountId: number, query: string, limit?: number) => {
    const self = listAccounts(ctx.db).find((a) => a.id === accountId)?.email
    return searchThreads(ctx.db, accountId, parseQuery(query, Date.now(), self), limit)
  })

  // Paged: Gmail's first page is 50 threads, and a search that stops there
  // silently hides older mail. `capped` tells the renderer more exists.
  ipcMain.handle('search:remote', (_e, accountId: number, query: string) =>
    remoteSearchPaged(ctx.db, accountId, query, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    ),
  )

  ipcMain.handle('unread:counts', () => {
    const counts: Record<number, number> = {}
    for (const a of listAccounts(ctx.db)) counts[a.id] = inboxUnreadCount(ctx.db, a.id)
    return counts
  })

  // Renderer computes the aggregate unread total (respecting per-account
  // badgeEnabled) and hands us a pre-rendered overlay icon. Windows shows it as
  // a taskbar overlay; setBadgeCount covers macOS/Linux (no-op on Windows).
  ipcMain.handle('badge:set', (e, count: number, dataUrl: string | null) => {
    app.setBadgeCount(count)
    const win = BrowserWindow.fromWebContents(e.sender)
    if (!win) return
    // setOverlayIcon is Windows-only; macOS/Linux are covered by setBadgeCount above.
    if (process.platform !== 'win32') return
    const overlay = dataUrl ? nativeImage.createFromDataURL(dataUrl) : null
    win.setOverlayIcon(overlay, count > 0 ? `${count} unread` : '')
  })

  // Sibling to unread:counts, scoped to one account: drives the sidebar's
  // per-view nav counts (inbox unread + total-thread counts elsewhere).
  ipcMain.handle('views:counts', (_e, accountId: number) => getViewCounts(ctx.db, accountId))

  ipcMain.handle('thread:open', async (_e, accountId: number, threadId: string) => {
    await openThread(ctx.db, accountId, threadId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    )
    return { thread: getThread(ctx.db, accountId, threadId), messages: getMessages(ctx.db, accountId, threadId) }
  })

  ipcMain.handle('attachment:get', async (_e, accountId: number, messageId: string, attachmentId: string) => {
    const { data } = await clientFor(ctx, accountId).getAttachment(messageId, attachmentId)
    return Buffer.from(data, 'base64url').toString('base64')
  })

  ipcMain.handle('images:isAllowed', (_e, accountId: number, senderEmail: string) =>
    isImageAllowed(ctx.db, accountId, senderEmail),
  )

  ipcMain.handle('images:allow', (_e, accountId: number, senderEmail: string) => {
    allowImages(ctx.db, accountId, senderEmail)
  })

  // Thread mutations all route through runOrQueue: server-first, but a failure
  // that is plainly transport (offline, 429, 5xx) applies the change locally and
  // queues it for the sync loop to replay, instead of rolling the user's action
  // back. The returned { queued } lets the renderer say "waiting to sync".
  const mutate = (
    accountId: number,
    threadId: string,
    kind: 'modify' | 'trash',
    add: string[] = [],
    remove: string[] = [],
  ): Promise<{ queued: boolean }> =>
    runOrQueue(ctx.db, accountId, threadId, kind, add, remove, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    )

  ipcMain.handle('thread:archive', (_e, accountId: number, threadId: string) =>
    mutate(accountId, threadId, 'modify', [], ['INBOX']),
  )

  ipcMain.handle('thread:untrash', (_e, accountId: number, threadId: string) =>
    untrashThreadAction(ctx.db, accountId, threadId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    ),
  )
  ipcMain.handle('thread:trash', (_e, accountId: number, threadId: string) =>
    mutate(accountId, threadId, 'trash'),
  )

  ipcMain.handle('thread:setRead', (_e, accountId: number, threadId: string, read: boolean) =>
    mutate(accountId, threadId, 'modify', read ? [] : ['UNREAD'], read ? ['UNREAD'] : []),
  )

  ipcMain.handle('threads:bulkModify', (_e, accountId: number, threadIds: string[], action: BulkAction) =>
    bulkModify(ctx.db, accountId, threadIds, action, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    ),
  )

  // Recipient autocomplete: builds (and caches) the account's contact
  // aggregate on first use, then re-ranks per keystroke against the cache.
  ipcMain.handle('contacts:suggest', (_e, accountId: number, query: string): ContactSuggestion[] => {
    let entry = contactCache.get(accountId)
    if (!entry) {
      const email = accountEmailById(ctx.db, accountId)
      entry = { email, contacts: aggregateContacts(ctx.db, accountId, email) }
      contactCache.set(accountId, entry)
    }
    return rankSuggestions(entry.contacts, entry.email, query, 8)
  })

  // Directory autocomplete: async sibling of contacts:suggest backed by the
  // People API domain directory. Every failure degrades to [] so the composer
  // keeps working on local history alone; sub-2-char queries never hit the
  // network. Token comes from the same per-account provider the Gmail client
  // uses.
  ipcMain.handle(
    'contacts:searchDirectory',
    async (_e, accountId: number, query: string): Promise<DirectoryPerson[]> => {
      const q = query.trim().toLowerCase()
      if (q.length < 2) return []
      let perAccount = directoryCache.get(accountId)
      if (!perAccount) {
        perAccount = new Map()
        directoryCache.set(accountId, perAccount)
      }
      const hit = perAccount.get(q)
      if (hit && Date.now() - hit.at < DIRECTORY_TTL_MS) {
        perAccount.delete(q) // re-insert to refresh LRU recency
        perAccount.set(q, hit)
        return hit.people
      }
      try {
        const token = await providerFor(ctx, accountId).getAccessToken()
        const people = await searchDirectory(token, q)
        perAccount.delete(q)
        perAccount.set(q, { at: Date.now(), people })
        if (perAccount.size > DIRECTORY_CACHE_MAX) {
          const oldest = perAccount.keys().next().value
          if (oldest !== undefined) perAccount.delete(oldest)
        }
        return people
      } catch (e) {
        if (!directoryLogged.has(accountId)) {
          directoryLogged.add(accountId)
          console.warn(`[directory] account ${accountId} search failed (logged once per session):`, e)
        }
        return []
      }
    },
  )

  // Recipient-suggestion avatars: fetches a directory hit's photo with the
  // account's bearer token and hands back a data: URL the renderer can put
  // straight in an <img>, never a hotlinked Google URL or a token. All the
  // security-relevant work (host allowlist, timeout, failure→null) lives in
  // fetchAvatarDataUrl; this handler only adds the per-account LRU cache.
  ipcMain.handle('avatar:get', async (_e, accountId: number, url: string): Promise<string | null> => {
    let perAccount = avatarCache.get(accountId)
    if (!perAccount) {
      perAccount = new Map()
      avatarCache.set(accountId, perAccount)
    }
    if (perAccount.has(url)) {
      const hit = perAccount.get(url) ?? null
      perAccount.delete(url) // re-insert to refresh LRU recency
      perAccount.set(url, hit)
      return hit
    }
    let dataUrl: string | null
    try {
      const token = await providerFor(ctx, accountId).getAccessToken()
      dataUrl = await fetchAvatarDataUrl(token, url)
    } catch {
      dataUrl = null // token mint failure degrades to the initials fallback too
    }
    perAccount.set(url, dataUrl)
    if (perAccount.size > AVATAR_CACHE_MAX) {
      const oldest = perAccount.keys().next().value
      if (oldest !== undefined) perAccount.delete(oldest)
    }
    return dataUrl
  })

  ipcMain.handle('compose:send', (_e, accountId: number, payload: ComposePayload) => {
    // Refuse a From address this account may not send from. Gmail would reject
    // the send anyway, but only after the composer has closed and the message is
    // queued — so validate against the cached verified aliases up front and let
    // the composer surface it while the draft is still on screen.
    const account = listAccounts(ctx.db).find((a) => a.id === accountId)
    if (account && !isSendableFrom(getSendAsCache(ctx.db, accountId), account.email, payload.from)) {
      throw new Error(`Cannot send from ${payload.from}: not a verified send-as address for ${account.email}`)
    }
    // Fresh read: the undo window reflects the current "Undo send window" setting.
    const undoMs = undoWindowMs(ctx.db)
    const id = enqueue(ctx.db, accountId, payload, undoMs)
    ctx.broadcast({ scope: 'outbox', accountId })
    // Delay the send by the undo window; the 15s sender loop is the safety net.
    setTimeout(() => {
      void processOutbox(ctx.db, accountId, clientFor(ctx, accountId), () =>
        ctx.broadcast({ scope: 'outbox', accountId }),
      ).catch((e) => console.warn('[sender] delayed send:', e))
    }, undoMs + 500)
    return id
  })

  ipcMain.handle('outbox:cancel', (_e, accountId: number, id: number) => {
    const payload = cancelPending(ctx.db, id)
    ctx.broadcast({ scope: 'outbox', accountId })
    return payload
  })

  ipcMain.handle('outbox:discard', (_e, accountId: number, id: number) => {
    discardOutboxItem(ctx.db, id)
    ctx.broadcast({ scope: 'outbox', accountId })
  })

  ipcMain.handle('outbox:list', (_e, accountId: number) => listOutbox(ctx.db, accountId))

  ipcMain.handle('outbox:retry', (_e, accountId: number, id: number) => {
    retryOutboxItem(ctx.db, id)
    ctx.broadcast({ scope: 'outbox', accountId })
    void processOutbox(ctx.db, accountId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'outbox', accountId }),
    ).catch((e) => console.warn('[sender] retry send:', e))
  })

  ipcMain.handle('sync:status', (_e, accountId: number) => ({
    backfillDone: getSyncState(ctx.db, accountId).backfillDone,
    // Thread actions applied locally that have not reached Gmail yet (offline).
    pendingActions: countPendingActions(ctx.db, accountId),
  }))

  // F9 / sync-now (wave 3): fire-and-forget — the tick broadcasts
  // store-changed events as results land, exactly like a scheduled pass.
  ipcMain.handle('sync:now', () => {
    ctx.syncNow?.()
  })

  ipcMain.handle('accounts:setMuted', (_e, accountId: number, muted: boolean) => {
    setNotificationsMuted(ctx.db, accountId, muted)
    ctx.broadcast({ scope: 'accounts' })
  })

  ipcMain.handle('accounts:setColor', (_e, accountId: number, color: string | null) => {
    setColor(ctx.db, accountId, color)
    ctx.broadcast({ scope: 'accounts' })
  })

  ipcMain.handle('accounts:setBadgeEnabled', (_e, accountId: number, enabled: boolean) => {
    setBadgeEnabled(ctx.db, accountId, enabled)
    ctx.broadcast({ scope: 'accounts' })
  })

  ipcMain.handle('accounts:setNotifySound', (_e, accountId: number, sound: NotifySoundId) => {
    setNotifySound(ctx.db, accountId, sound)
    ctx.broadcast({ scope: 'accounts' })
  })

  ipcMain.handle('accounts:reorder', (_e, orderedIds: number[]) => {
    reorderAccounts(ctx.db, orderedIds)
    ctx.broadcast({ scope: 'accounts' })
  })

  // Local sign-out only — see removeAccount's doc comment. Drops the cached
  // GmailClient too, since it holds a token-refresh timer keyed by this id.
  ipcMain.handle('accounts:remove', (_e, accountId: number) => {
    clients.delete(accountId)
    settingsClients.delete(accountId)
    providers.delete(accountId)
    evictDirectoryCache(accountId)
    clearSendAsCache(ctx.db, accountId)
    clearActionsForAccount(ctx.db, accountId)
    removeAccount(ctx.db, accountId)
    ctx.broadcast({ scope: 'accounts' })
  })

  ipcMain.handle('thread:setLabels', (_e, accountId: number, threadId: string, add: string[], remove: string[]) =>
    mutate(accountId, threadId, 'modify', add, remove),
  )
  ipcMain.handle('thread:setStarred', (_e, accountId: number, threadId: string, starred: boolean) =>
    mutate(accountId, threadId, 'modify', starred ? ['STARRED'] : [], starred ? [] : ['STARRED']),
  )

  // Wave-3 shortcut actions: same shape as thread:setStarred (server-first
  // label sugar + threads broadcast).
  ipcMain.handle('thread:reportSpam', (_e, accountId: number, threadId: string) =>
    mutate(accountId, threadId, 'modify', ['SPAM'], ['INBOX']),
  )
  ipcMain.handle('thread:mute', (_e, accountId: number, threadId: string) =>
    mutate(accountId, threadId, 'modify', ['MUTE'], ['INBOX']),
  )
  ipcMain.handle('thread:setImportant', (_e, accountId: number, threadId: string, important: boolean) =>
    mutate(accountId, threadId, 'modify', important ? ['IMPORTANT'] : [], important ? [] : ['IMPORTANT']),
  )

  // Print (wave 3): the renderer builds the printable HTML (lib/printDocument
  // — script-less CSP baked into the document); a hidden sandboxed window
  // renders it and opens the system print dialog. The data: URL keeps the
  // content off disk. Destroyed when the dialog resolves either way; if
  // Chromium never calls back (never observed), the stray hidden window lives
  // until app quit — accepted.
  ipcMain.handle('thread:print', async (_e, html: string) => {
    const win = new BrowserWindow({
      show: false,
      webPreferences: { sandbox: true, contextIsolation: true, nodeIntegration: false },
    })
    try {
      await win.loadURL(`data:text/html;charset=utf-8,${encodeURIComponent(html)}`)
      win.webContents.print({ printBackground: true }, () => win.destroy())
    } catch (e) {
      win.destroy()
      throw e
    }
  })

  // A move to Trash is Gmail's trash endpoint, not a label write (same routing
  // moveThread does); everything else is an add/remove pair.
  ipcMain.handle('thread:move', (_e, accountId: number, threadId: string, target: string, removeLabel: string | null) =>
    target === 'TRASH'
      ? mutate(accountId, threadId, 'trash')
      : mutate(accountId, threadId, 'modify', [target], removeLabel && removeLabel !== target ? [removeLabel] : []),
  )

  const relabel = async (accountId: number): Promise<void> => {
    await syncLabels(ctx.db, accountId, clientFor(ctx, accountId), () => ctx.broadcast({ scope: 'labels', accountId }))
  }
  ipcMain.handle('label:create', async (_e, accountId: number, name: string, colorBg?: string, colorText?: string) => {
    await clientFor(ctx, accountId).createLabel(
      colorBg ? { name, color: { backgroundColor: colorBg, textColor: colorText ?? '#ffffff' } } : { name },
    )
    await relabel(accountId)
  })
  ipcMain.handle(
    'label:update',
    async (_e, accountId: number, labelId: string, name: string, colorBg?: string, colorText?: string) => {
      await clientFor(ctx, accountId).updateLabel(
        labelId,
        colorBg ? { name, color: { backgroundColor: colorBg, textColor: colorText ?? '#ffffff' } } : { name },
      )
      await relabel(accountId)
    },
  )
  ipcMain.handle(
    'label:setVisibility',
    async (
      _e,
      accountId: number,
      labelId: string,
      labelListVisibility: 'labelShow' | 'labelShowIfUnread' | 'labelHide',
      messageListVisibility: 'show' | 'hide',
    ) => {
      const name = listLabelRows(ctx.db, accountId).find((l) => l.id === labelId)?.name
      await clientFor(ctx, accountId).updateLabel(labelId, {
        ...(name ? { name } : {}),
        labelListVisibility,
        messageListVisibility,
      })
      // Update the local row immediately, then broadcast so the sidebar
      // re-renders without waiting for a full label resync.
      setLabelVisibility(ctx.db, accountId, labelId, labelListVisibility, messageListVisibility)
      ctx.broadcast({ scope: 'labels', accountId })
    },
  )
  ipcMain.handle('label:delete', async (_e, accountId: number, labelId: string) => {
    await clientFor(ctx, accountId).deleteLabel(labelId)
    await relabel(accountId)
    // Forget any cross-account copy history recorded under this label so a
    // future re-drag of the same label copies afresh (no mail is deleted).
    forgetTransfersForLabel(ctx.db, accountId, labelId)
    ctx.broadcast({ scope: 'threads', accountId }) // threads lose the label remotely; deltas will reconcile rows
    ctx.broadcast({ scope: 'transfers' }) // any removed in-flight rows leave the strip
  })

  ipcMain.handle('thread:transfer', async (_e, sourceAccountId: number, threadId: string, targetAccountId: number) => {
    let msgs = getMessages(ctx.db, sourceAccountId, threadId)
    if (msgs.length === 0) {
      await openThread(ctx.db, sourceAccountId, threadId, clientFor(ctx, sourceAccountId), () => {})
      msgs = getMessages(ctx.db, sourceAccountId, threadId)
    }
    const thread = getThread(ctx.db, sourceAccountId, threadId)
    enqueueTransfers(
      ctx.db,
      msgs.map((m) => ({
        sourceAccountId, targetAccountId, messageId: m.id,
        threadSubject: thread?.subject ?? m.subject, targetLabelId: 'INBOX', unread: thread?.unread ?? false,
      })),
    )
    ctx.broadcast({ scope: 'transfers' })
    void processTransfers(
      ctx.db, (id) => clientFor(ctx, id), () => ctx.broadcast({ scope: 'transfers' }), Date.now(),
      (done) => notifyTransferDone(ctx, done),
      // Moving mail may create labels on the target; refresh so they appear in
      // the sidebar and a later move reuses them instead of creating duplicates.
      (accountId) => syncLabels(ctx.db, accountId, clientFor(ctx, accountId), () => ctx.broadcast({ scope: 'labels', accountId })),
    ).catch((e) => console.warn('[transfer] immediate:', e))
  })
  ipcMain.handle('label:copyToAccount:preview', async (_e, sourceAccountId: number, labelId: string, targetAccountId: number) => {
    return previewLabelCopy(ctx.db, clientFor(ctx, sourceAccountId), sourceAccountId, targetAccountId, labelId)
  })
  ipcMain.handle('label:copyToAccount:start', async (_e, sourceAccountId: number, labelId: string, labelName: string, targetAccountId: number) => {
    const all = await enumerateLabelMessageIds(clientFor(ctx, sourceAccountId), labelId)
    if (all.length === 0) return { enqueued: 0 }
    // Resolve the target label by name (create if missing), carrying the source
    // label's color — Gmail only accepts its own palette; the store keeps the
    // backgroundColor. Refresh the target's labels so a freshly created one is
    // live for the partition below and shows in the sidebar.
    const sourceColorBg = listLabelRows(ctx.db, sourceAccountId).find((l) => l.id === labelId)?.color ?? null
    const color = gmailLabelColorPair(sourceColorBg)
    const targetLabelId = await resolveTargetLabelId(ctx.db, clientFor(ctx, targetAccountId), targetAccountId, labelName, color)
    await syncLabels(ctx.db, targetAccountId, clientFor(ctx, targetAccountId), () => ctx.broadcast({ scope: 'labels', accountId: targetAccountId }))
    // Split the label's mail: import what the target lacks; for mail it already
    // has under another label, just add this label to the existing copy (no
    // duplicate); leave mail already under this label alone.
    const { toImport, toApply } = planLabelTargets(ctx.db, sourceAccountId, targetAccountId, all, targetLabelId)
    if (toImport.length + toApply.length === 0) return { enqueued: 0 }
    enqueueTransfers(ctx.db, [
      ...toImport.map((messageId) => ({
        sourceAccountId, targetAccountId, messageId, threadSubject: labelName, targetLabelId, unread: false, kind: 'copy' as const,
      })),
      ...toApply.map(({ messageId, targetMessageId }) => ({
        sourceAccountId, targetAccountId, messageId, threadSubject: labelName, targetLabelId, unread: false,
        kind: 'label' as const, targetMessageId,
      })),
    ])
    ctx.broadcast({ scope: 'transfers' })
    void processTransfers(ctx.db, (id) => clientFor(ctx, id), () => ctx.broadcast({ scope: 'transfers' }), Date.now(), (done) => notifyTransferDone(ctx, done))
      .catch((e) => console.warn('[label-copy] immediate:', e))
    return { enqueued: toImport.length + toApply.length }
  })
  ipcMain.handle('transfers:list', () => listActiveTransfers(ctx.db))
  ipcMain.handle('transfers:retry', (_e, id: number) => {
    retryTransfer(ctx.db, id)
    ctx.broadcast({ scope: 'transfers' })
    void processTransfers(ctx.db, (cid) => clientFor(ctx, cid), () => ctx.broadcast({ scope: 'transfers' }), Date.now(), (done) => notifyTransferDone(ctx, done))
      .catch((e) => console.warn('[transfer] retry:', e))
  })
  ipcMain.handle('transfers:discard', (_e, id: number) => {
    discardTransfer(ctx.db, id)
    ctx.broadcast({ scope: 'transfers' })
  })

  ipcMain.handle('draft:save', (_e, accountId: number, draftId: string | null, payload: ComposePayload) =>
    saveDraft(ctx.db, accountId, draftId, payload, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'drafts', accountId }),
    ),
  )
  ipcMain.handle('drafts:list', (_e, accountId: number) => listDraftRows(ctx.db, accountId))
  ipcMain.handle('drafts:refresh', (_e, accountId: number) =>
    refreshDrafts(ctx.db, accountId, clientFor(ctx, accountId), () => ctx.broadcast({ scope: 'drafts', accountId })),
  )
  ipcMain.handle('draft:discard', (_e, accountId: number, draftId: string) =>
    discardDraft(ctx.db, accountId, draftId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'drafts', accountId }),
    ),
  )
  ipcMain.handle('thread:snooze', (_e, accountId: number, threadId: string, wakeAt: number) =>
    snoozeThreadAction(ctx.db, accountId, threadId, wakeAt, clientFor(ctx, accountId), () => {
      ctx.broadcast({ scope: 'threads', accountId })
      ctx.broadcast({ scope: 'snoozes', accountId })
    }),
  )
  ipcMain.handle('thread:unsnooze', (_e, accountId: number, threadId: string) =>
    unsnoozeThreadAction(ctx.db, accountId, threadId, clientFor(ctx, accountId), () => {
      ctx.broadcast({ scope: 'threads', accountId })
      ctx.broadcast({ scope: 'snoozes', accountId })
    }),
  )
  ipcMain.handle('snoozes:list', (_e, accountId: number) => listSnoozedThreads(ctx.db, accountId))

  ipcMain.handle('settings:get', () => getSettings(ctx.db))
  ipcMain.handle('settings:set', (_e, partial: Partial<Settings>) => {
    setSettings(ctx.db, partial)
    if (partial.autoStart !== undefined) applyAutoStart(partial.autoStart)
    ctx.broadcast({ scope: 'settings' })
    return getSettings(ctx.db)
  })

  // Compose layout picker: the user's own saved templates (Task 3's storage
  // layer). Global, not per-account.
  ipcMain.handle('templates:list', () => listTemplates(ctx.db))
  ipcMain.handle('templates:create', (_e, name: string, html: string) => createTemplate(ctx.db, name, html))
  ipcMain.handle('templates:rename', (_e, id: number, name: string) => renameTemplate(ctx.db, id, name))
  ipcMain.handle('templates:delete', (_e, id: number) => deleteTemplate(ctx.db, id))

  // "Set as default mail app": current-state check + explicit set, both
  // reporting the post-call state so the button label always reflects reality.
  ipcMain.handle('app:defaultMail:get', () => app.isDefaultProtocolClient('mailto'))
  ipcMain.handle('app:defaultMail:set', () => {
    app.setAsDefaultProtocolClient('mailto')
    return app.isDefaultProtocolClient('mailto')
  })

  // Gmail settings parity (Task 1). Every handler runs server-first through the
  // SettingsService, which marks the account's scope state and returns a typed
  // { scopeError: true } on 403-insufficient-scope instead of throwing. No local
  // caches here — later tasks own caches and UI.
  ipcMain.handle('gmailSettings:scopeState', (_e, accountId: number) => settings.getScopeState(accountId))
  ipcMain.handle('gmailSettings:getVacation', (_e, accountId: number) => settings.getVacation(accountId))
  ipcMain.handle('gmailSettings:setVacation', (_e, accountId: number, v: VacationSettings) =>
    settings.setVacation(accountId, v),
  )
  ipcMain.handle('gmailSettings:getSignature', (_e, accountId: number) => settings.getSignature(accountId))
  ipcMain.handle('gmailSettings:setSignature', async (_e, accountId: number, html: string) => {
    // Server-first, then cache the confirmed server value under signature:<id>
    // (only when the write actually reached Gmail — a scopeError leaves the
    // legacy/local fallback untouched).
    const result = await settings.setSignature(accountId, html)
    // Cache only a real server value — a scopeError or no-primary (unavailable)
    // leaves the legacy/local fallback untouched.
    if (!isScopeError(result) && !isUnavailable(result)) setSignatureCache(ctx.db, accountId, result)
    return result
  })
  // Per-account signature cache (offline display + compose seeding). Null when
  // this account has never had a server signature written locally.
  ipcMain.handle('gmailSettings:getSignatureCache', (_e, accountId: number) => getSignatureCache(ctx.db, accountId))
  // Send-as aliases: refresh from Gmail and cache the result, so the composer's
  // From picker can open from cache (instant, and works offline). A scopeError
  // leaves the existing cache alone rather than blanking the picker.
  ipcMain.handle('gmailSettings:listSendAs', async (_e, accountId: number) => {
    const result = await settings.listSendAs(accountId)
    if (!isScopeError(result)) setSendAsCache(ctx.db, accountId, result)
    return result
  })
  ipcMain.handle('gmailSettings:getSendAsCache', (_e, accountId: number) => getSendAsCache(ctx.db, accountId))
  ipcMain.handle('gmailSettings:listFilters', (_e, accountId: number) => settings.listFilters(accountId))
  ipcMain.handle('gmailSettings:createFilter', (_e, accountId: number, spec: FilterSpec) =>
    settings.createFilter(accountId, spec),
  )
  ipcMain.handle('gmailSettings:deleteFilter', (_e, accountId: number, id: string) =>
    settings.deleteFilter(accountId, id),
  )
  ipcMain.handle('gmailSettings:getImap', (_e, accountId: number) => settings.getImap(accountId))
  ipcMain.handle('gmailSettings:setImap', (_e, accountId: number, enabled: boolean) =>
    settings.setImap(accountId, enabled),
  )
  ipcMain.handle('gmailSettings:getPop', (_e, accountId: number) => settings.getPop(accountId))
  ipcMain.handle('gmailSettings:setPop', (_e, accountId: number, enabled: boolean) => settings.setPop(accountId, enabled))
  ipcMain.handle('gmailSettings:getLanguage', (_e, accountId: number) => settings.getLanguage(accountId))
  ipcMain.handle('gmailSettings:setLanguage', (_e, accountId: number, displayLanguage: string) =>
    settings.setLanguage(accountId, displayLanguage),
  )
  ipcMain.handle('gmailSettings:getAutoForwarding', (_e, accountId: number) => settings.getAutoForwarding(accountId))

  // Compose "insert from Drive" picker (Task 6 backend; Task 7 owns the UI).
  // Read-only — list/search only (drive.metadata.readonly is all it needs).
  // Accounts connected before that scope was added keep tokens without it
  // until reconnect, so a 403-insufficient-scope failure returns the typed
  // ScopeError instead of throwing; any other 403 is a genuine permission
  // denial and still throws (the picker renders it as a load failure).
  ipcMain.handle('drive:listRecent', async (_e, accountId: number) => {
    try {
      return await driveFor(ctx, accountId).listRecent()
    } catch (e) {
      if (scopeInsufficient(e)) return { scopeError: true }
      throw e
    }
  })

  ipcMain.handle('drive:search', async (_e, accountId: number, query: string) => {
    try {
      return await driveFor(ctx, accountId).search(query)
    } catch (e) {
      if (scopeInsufficient(e)) return { scopeError: true }
      throw e
    }
  })

  ipcMain.handle('drive:listFolder', async (_e, accountId: number, parentId: string) => {
    try {
      return await driveFor(ctx, accountId).listFolder(parentId)
    } catch (e) {
      if (scopeInsufficient(e)) return { scopeError: true }
      throw e
    }
  })

  ipcMain.handle('drive:listSharedDriveFolders', async (_e, accountId: number) => {
    try {
      return await driveFor(ctx, accountId).listSharedDriveFolders()
    } catch (e) {
      if (scopeInsufficient(e)) return { scopeError: true }
      throw e
    }
  })

  ipcMain.handle(
    'drive:listInDrive',
    async (_e, accountId: number, driveId: string, parentId?: string) => {
      try {
        return await driveFor(ctx, accountId).listInDrive(driveId, parentId)
      } catch (e) {
        if (scopeInsufficient(e)) return { scopeError: true }
        throw e
      }
    },
  )

  ipcMain.handle('drive:listSharedWithMe', async (_e, accountId: number) => {
    try {
      return await driveFor(ctx, accountId).listSharedWithMe()
    } catch (e) {
      if (scopeInsufficient(e)) return { scopeError: true }
      throw e
    }
  })

  // Compose "propose times" free/busy lookup (Task 8 backend; the picker UI is
  // a later dispatch). Read-only — nothing here creates or edits events.
  // Accounts connected before calendar.readonly was added keep tokens without
  // it until reconnect, so a 403-insufficient-scope failure returns the typed
  // ScopeError instead of throwing; any other 403 is a genuine permission
  // denial and still throws.
  ipcMain.handle('calendar:openSlots', async (_e, accountId: number) => {
    const now = Date.now()
    const windows = workdayWindows(now, 7, 9, 17)
    if (windows.length === 0) return []
    const timeMax = Math.max(...windows.map((w) => w.end))
    try {
      const busy = await new FreeBusyClient(providerFor(ctx, accountId)).query(now, timeMax)
      return openSlots(windows, busy, 30)
    } catch (e) {
      if (scopeInsufficient(e)) return { scopeError: true }
      throw e
    }
  })
}
