/**
 * Root React component and top-level state owner for the renderer. Holds all
 * app state (accounts, threads, labels, drafts, snoozes, settings, view
 * routing, composer, pagination) and orchestrates every mutation through
 * optimistic local updates plus `api.ts` IPC calls to the main process, wires
 * the global keyboard-shortcut router, and lays out the rail/sidebar/list/
 * reader/composer/settings surfaces.
 */

import { useCallback, useEffect, useRef, useState } from 'react'
import type {
  AccountRow,
  ComposePayload,
  ComposeSeed,
  DraftRow,
  LabelRow,
  MessageRow,
  OutboxRow,
  Pane,
  SnoozedThread,
  ThreadRow,
  TransferRow,
  ViewCounts,
} from '../../shared/types'
import { clampPage, RAIL_WIDTH } from '../../shared/types'
import type { BulkAction } from '../../shared/types'
import { forwardSeed } from '../../shared/forward'
import { payloadToSeed, replyDraft } from '../../shared/reply'
import { inverseDelta, isEmptyDelta, type LabelDelta } from '../../shared/undo'
import { defaultAlias, findAlias, type SendAsAlias } from '../../shared/sendAs'
import {
  ACCENT_COLORS,
  type AccentName,
  DEFAULT_SETTINGS,
  type InboxType,
  listColumnsTemplate,
  resolveSignature,
  type Settings,
  sidebarWidthPx,
  type UiScale,
  uiZoom,
} from '../../shared/settings'
import { api, onMailtoSeed, onNotificationSound, onOpenThread, onPaneChanged, onPaneFallback, onStoreChanged, onTransferDone, wasQueued } from './api'
import { AccountSwitcher } from './components/AccountSwitcher'
import { Composer } from './components/Composer'
import { DropBar } from './components/DropBar'
import { ArrowLeft, Clock, Close, Refresh, Trash, Warning } from './components/icons'
import { GMAIL_LABEL_COLORS, LabelManager } from './components/LabelManager'
import type { LabelMenuActions } from './lib/labelMenu'
import { MoveToMenu } from './components/MoveToMenu'
import { Rail } from './components/Rail'
import { ReconnectBar } from './components/ReconnectBar'
import { ReconnectDialog } from './components/ReconnectDialog'
import { disconnectedAccounts, reconnectErrorMessage, shouldPromptReconnect } from './lib/reconnectState'
import { SearchBar } from './components/SearchBar'
import { SettingsView } from './components/SettingsView'
import { ShortcutCheatSheet } from './components/ShortcutCheatSheet'
import { ShortcutSettingsModal } from './components/ShortcutSettingsModal'
import { Sidebar } from './components/Sidebar'
import { ActivityBar, LoadingBlock, Spinner } from './components/Spinner'
import { QuickSettings } from './components/QuickSettings'
import { ThreadList } from './components/ThreadList'
import { ThreadReader } from './components/ThreadReader'
import { setLocale, useT, type TFunction } from './i18n'
import { renderBadgeIcon } from './lib/badge'
import { groupThreads } from './lib/dateGroups'
import { folderChipFor } from './lib/folderChip'
import { isBusy, loadPlaceholder } from './lib/loadingState'
import { useDelayedFlag, usePending } from './lib/usePending'
import type { MoveTarget } from './lib/moveTo'
import { refreshKindFor } from './lib/refreshKind'
import { buildPrintDocument } from './lib/printDocument'
import { nextSelection, selectWhere } from './lib/selection'
import { detectPlatform, routeShortcut, type PendingPrefix } from './lib/shortcuts'
import { snoozePresets } from './lib/snoozePresets'
import { playSound } from './lib/sound'
import { undoTarget } from './lib/undoSend'
import { aggregateUnreadBadge } from './lib/unreadBadge'
import { useTheme } from './lib/useTheme'

export type View =
  | { kind: 'inbox' }
  | { kind: 'label'; labelId: string; labelName: string }
  | { kind: 'search'; query: string }
  | { kind: 'drafts' }
  | { kind: 'snoozed' }
  | { kind: 'settings' }

// Global UI zoom: apply the scale as CSS `zoom` on the mount root so the whole
// app (including fixed-position menus rendered inside it) scales uniformly.
// The root's box is compensated by 1/zoom so the scaled layout still fills the
// window exactly (browser-zoom behavior) instead of overflowing it.
function applyUiScale(scale: UiScale): void {
  const root = document.getElementById('root')
  if (!root) return
  const z = uiZoom(scale)
  root.style.zoom = String(z)
  root.style.width = `calc(100vw / ${z})`
  root.style.height = `calc(100vh / ${z})`
}

function applyAccent(accent: AccentName): void {
  const root = document.documentElement
  root.style.setProperty('--accent', ACCENT_COLORS[accent])
  root.style.setProperty('--accent-soft', `${ACCENT_COLORS[accent]}14`)
}

// Resolved once: the renderer's OS, for the reserved-chord guard (Ctrl+Q
// shadows app quit off Windows) and the cheat sheet's key labels.
const SHORTCUT_PLATFORM = detectPlatform(navigator.platform)

function bulkToastMessage(action: BulkAction, okCount: number, total: number, t: TFunction): string {
  if (okCount === total) {
    return action === 'archive' ? t('bulk.archived') : action === 'trash' ? t('bulk.trashed') : t('bulk.markedRead')
  }
  const vars = { ok: okCount, total }
  return action === 'archive'
    ? t('bulk.partialArchived', vars)
    : action === 'trash'
      ? t('bulk.partialTrashed', vars)
      : t('bulk.partialMarkedRead', vars)
}

// "1–50 of 234" per design (docs/design/Gmail.dc.html toolbar, ~line 170); an
// empty view reads "0 of 0" rather than "1–0 of 0".
function pageLabel(page: number, total: number, pageSize: number, t: TFunction): string {
  if (total === 0) return t('list.pageEmpty')
  const start = page * pageSize + 1
  const end = Math.min(total, (page + 1) * pageSize)
  return t('list.pageRange', { start, end, total })
}

export default function App() {
  const t = useT()
  const [accounts, setAccounts] = useState<AccountRow[]>([])
  const [selectedAccountId, setSelectedAccountId] = useState<number | null>(null)
  const [threads, setThreads] = useState<ThreadRow[]>([])
  const [openedThread, setOpenedThread] = useState<{ thread: ThreadRow; messages: MessageRow[] } | null>(null)
  const [busy, setBusy] = useState(false)
  const [composer, setComposer] = useState<{ seed: ComposeSeed | null; nonce: number } | null>(null)
  const composerNonceRef = useRef(0)
  const openComposer = useCallback((seed: ComposeSeed | null) => {
    composerNonceRef.current += 1
    setComposer({ seed, nonce: composerNonceRef.current })
  }, [])
  const [outbox, setOutbox] = useState<OutboxRow[]>([])
  const [transfers, setTransfers] = useState<TransferRow[]>([])
  const [drafts, setDrafts] = useState<DraftRow[]>([])
  const [snoozed, setSnoozed] = useState<SnoozedThread[]>([])
  const [nowTick, setNowTick] = useState(Date.now())
  const [unreadCounts, setUnreadCounts] = useState<Record<number, number>>({})
  const [viewCounts, setViewCounts] = useState<ViewCounts>({
    inbox: 0,
    starred: 0,
    important: 0,
    snoozed: 0,
    sent: 0,
    drafts: 0,
    archive: 0,
    spam: 0,
    trash: 0,
    allmail: 0,
    social: 0,
    updates: 0,
    forums: 0,
    promotions: 0,
  })
  const [backfillDone, setBackfillDone] = useState(false)
  const [view, setView] = useState<View>({ kind: 'inbox' })
  const [remoteBusy, setRemoteBusy] = useState(false)
  const [labels, setLabels] = useState<LabelRow[]>([])
  const [managingLabels, setManagingLabels] = useState(false)
  const [quickSettingsOpen, setQuickSettingsOpen] = useState(false)
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set())
  // Anchor for file-manager range selection: the last row explicitly toggled or
  // ctrl-clicked. Shift-clicks re-range from it without moving it. It clears
  // whenever the selection clears (same triggers below).
  const [anchorId, setAnchorId] = useState<string | null>(null)
  const [toast, setToast] = useState<string | null>(null)
  // The undo attached to the current toast, if the action that raised it is
  // reversible. Cleared together with the toast, so an undo can never outlive
  // the message that offered it.
  const [toastUndo, setToastUndo] = useState<(() => void) | null>(null)
  // Ids of rows mid-optimistic-removal: they animate out (fade+collapse) before
  // being committed out of `threads`. See optimisticRemove below.
  const [removingIds, setRemovingIds] = useState<Set<string>>(new Set())
  const [draggingThread, setDraggingThread] = useState(false)
  // Embedded Chat/Meet panes live as main-process WebContentsViews; the
  // renderer only tracks which pane is active (to know when to show the
  // login-wall fallback banner) and the last fallback event.
  const [paneFallback, setPaneFallback] = useState<{ pane: Pane; url: string; message: string } | null>(null)
  const [settings, setSettings] = useState<Settings>(DEFAULT_SETTINGS)
  const [cheatSheetOpen, setCheatSheetOpen] = useState(false)
  // Accounts already shown in the reconnect modal this app run. Deliberately
  // in-memory: "Later" silences the modal for the accounts that are broken
  // right now, a newly broken account still raises it, and a restart shows it
  // again. The ReconnectBar is unaffected and stays until every account is back.
  const [promptedReconnect, setPromptedReconnect] = useState<ReadonlySet<number>>(new Set())
  const [reconnectDialogOpen, setReconnectDialogOpen] = useState(false)
  const [moveToOpen, setMoveToOpen] = useState(false)
  const [shortcutEditorOpen, setShortcutEditorOpen] = useState(false)
  const [labelsSignal, setLabelsSignal] = useState(0)
  // Tracks whether ThreadReader currently has an attachment-preview overlay
  // open (see uiState.overlayOpen wiring below).
  const [previewOverlayOpen, setPreviewOverlayOpen] = useState(false)
  // Per-account server-signature cache for compose seeding (SP-T3). New
  // messages seed from the ACTIVE account's cached Gmail signature, falling
  // back to the legacy global signature when the account has none.
  const [activeSignatureCache, setActiveSignatureCache] = useState<string | null>(null)
  // The active account's send-as aliases, backing the composer's From picker.
  const [aliases, setAliases] = useState<SendAsAlias[]>([])
  // App rail (Shell Task 2): active pane owned here, dumb Rail just renders
  // it. 'mail' is the existing app; 'calendar'/'chat'/'meet' are embedded
  // Google-web panes owned by the main process.
  const [pane, setPane] = useState<Pane>('mail')
  const selectPane = useCallback((next: Pane) => {
    setPane(next)
    void api.setPane(next)
  }, [])
  const toggleSidebar = () => {
    if (pane !== 'mail') return
    changeSettings({ sidebarCollapsed: !settings.sidebarCollapsed })
  }
  const [defaultMailApp, setDefaultMailApp] = useState(false)
  const signaturePersistTimer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const pendingSignatureRef = useRef<Partial<Settings> | null>(null)
  // Resolve settings.theme to <html data-theme> and follow the OS live when
  // set to 'system'. Runs on the default 'system' before settings load, so
  // dark users get the dark palette on first paint.
  useTheme(settings.theme)
  // Apply the persisted app language: on settings load and whenever the App
  // tab changes it. setLocale re-renders every useT() subscriber.
  useEffect(() => {
    setLocale(settings.appLanguage)
  }, [settings.appLanguage])
  // Offset pagination (Task 3c): applies to inbox + label/system views only
  // (everything served by listThreads/listThreadsByLabel). page is 0-based;
  // it resets to 0 on view/label/query/account change but is held steady
  // across sync-driven store-change reloads.
  const [page, setPage] = useState(0)
  const [total, setTotal] = useState(0)
  const searchInputRef = useRef<HTMLInputElement>(null)
  const selectedAccountIdRef = useRef(selectedAccountId)
  selectedAccountIdRef.current = selectedAccountId
  const viewRef = useRef(view)
  viewRef.current = view
  const pageRef = useRef(page)
  pageRef.current = page
  // Page size is a live setting (Inbox tab). Keep a ref so loadView and the
  // sync-driven reloads read the current value without widening their deps.
  const pageSizeRef = useRef(settings.pageSize)
  pageSizeRef.current = settings.pageSize
  // Inbox type re-sorts the inbox server-side; keep a ref so loadView reads the
  // current value without widening its deps.
  const inboxTypeRef = useRef(settings.inboxType)
  inboxTypeRef.current = settings.inboxType
  // Refs so the (stable-identity) selection handler reads the current thread
  // order and range anchor without widening its deps or re-subscribing rows.
  const threadsRef = useRef(threads)
  threadsRef.current = threads
  const anchorIdRef = useRef(anchorId)
  anchorIdRef.current = anchorId
  const selectedIdsRef = useRef(selectedIds)
  selectedIdsRef.current = selectedIds

  // In-flight tracking behind every loading indicator in the shell. Three
  // classes, because they surface differently: `list` = a store read feeding
  // the visible list/drafts/snoozed (spinner in place of the empty state),
  // `reader` = opening a thread (spinner in the reading pane), `refresh` = a
  // Gmail fetch (spinning refresh icon). All three also feed the activity bar.
  const { pending: listLoading, track: trackList } = usePending()
  const { pending: readerLoading, track: trackReader } = usePending()
  const { pending: refreshing, track: trackRefresh } = usePending()

  const reloadAccounts = useCallback(() => {
    void api.listAccounts().then((list) => {
      setAccounts(list)
      // Also re-derives selection after an account is removed (Task 7): a
      // `cur` that no longer exists in the fresh list falls back to the
      // first remaining account rather than sticking to a deleted id.
      setSelectedAccountId((cur) => (cur != null && list.some((a) => a.id === cur) ? cur : (list[0]?.id ?? null)))
    })
  }, [])

  const reloadThreads = useCallback(
    (accountId: number) => {
      setPage(0)
      void trackList(
        api.listThreads(accountId, 0).then(({ threads: t, total: tot }) => {
          if (accountId === selectedAccountIdRef.current) {
            setThreads(t)
            setTotal(tot)
          }
        }),
      )
    },
    [trackList],
  )

  const reloadUnread = useCallback(() => void api.unreadCounts().then(setUnreadCounts), [])

  const reloadViewCounts = useCallback((accountId: number) => {
    void api.viewCounts(accountId).then((c) => {
      if (accountId === selectedAccountIdRef.current) setViewCounts(c)
    })
  }, [])

  const reloadLabels = useCallback((accountId: number) => {
    void api.listLabels(accountId).then((l) => {
      if (accountId === selectedAccountIdRef.current) setLabels(l)
    })
  }, [])

  const reloadDrafts = useCallback(
    (accountId: number) => {
      void trackList(
        api.listDrafts(accountId).then((d) => {
          if (accountId === selectedAccountIdRef.current) setDrafts(d)
        }),
      )
    },
    [trackList],
  )

  const reloadSnoozed = useCallback(
    (accountId: number) => {
      void trackList(
        api.listSnoozed(accountId).then((s) => {
          if (accountId === selectedAccountIdRef.current) setSnoozed(s)
        }),
      )
    },
    [trackList],
  )

  // offset is explicit at every call site: page-changing callers (select a
  // view/label, switch account, flip page) pass the offset they intend;
  // sync-driven store-change reloads pass the *current* offset (pageRef) so
  // they don't yank the user back to page 1. Search/drafts/snoozed are not
  // paginated (brief: bespoke panels, plain totals or none).
  //
  // A reload's reported total can shrink out from under the offset it was
  // asked for (e.g. a bulk action archives everything on the current page):
  // clampPage decides whether the requested page is still valid. When it
  // isn't, we adopt the clamped page and re-issue the load at its offset
  // instead of committing the now out-of-range response. clampPage is
  // idempotent, so the re-issued load's own clamp check is a no-op once the
  // new offset is in range — this can't recurse forever.
  const loadView = useCallback(
    (accountId: number, v: View, offset: number) => {
      const applyPage = (
        t: ThreadRow[],
        tot: number,
        matches: () => boolean,
      ): void => {
        if (accountId !== selectedAccountIdRef.current || !matches()) return
        const pageSize = pageSizeRef.current
        const requestedPage = offset / pageSize
        const clamped = clampPage(requestedPage, tot, pageSize)
        if (clamped !== requestedPage) {
          setPage(clamped)
          loadView(accountId, v, clamped * pageSize)
          return
        }
        setThreads(t)
        setTotal(tot)
      }
      // Every branch is wrapped in trackList so the list can tell "still
      // loading" from "nothing here". The wrap goes around the whole chain,
      // including applyPage: clearing the flag before the rows land would flash
      // the empty state for a frame.
      if (v.kind === 'inbox')
        void trackList(
          api.listThreads(accountId, offset, pageSizeRef.current, inboxTypeRef.current).then(({ threads: t, total: tot }) =>
            applyPage(t, tot, () => viewRef.current.kind === 'inbox' && pageRef.current * pageSizeRef.current === offset),
          ),
        )
      else if (v.kind === 'label')
        void trackList(
          api.listThreadsByLabel(accountId, v.labelId, offset, pageSizeRef.current).then(({ threads: t, total: tot }) =>
            applyPage(
              t,
              tot,
              () =>
                viewRef.current.kind === 'label' &&
                viewRef.current.labelId === v.labelId &&
                pageRef.current * pageSizeRef.current === offset,
            ),
          ),
        )
      else if (v.kind === 'search')
        void trackList(
          api.searchLocal(accountId, v.query).then((t) => {
            if (
              accountId === selectedAccountIdRef.current &&
              viewRef.current.kind === 'search' &&
              viewRef.current.query === v.query
            )
              setThreads(t)
          }),
        )
      else if (v.kind === 'drafts') {
        setThreads([])
        reloadDrafts(accountId)
      } else if (v.kind === 'snoozed') {
        setThreads([])
        reloadSnoozed(accountId)
      } else setThreads([])
    },
    [reloadDrafts, reloadSnoozed, trackList],
  )

  const openThreadById = useCallback(
    (accountId: number, threadId: string) => {
      // The previously opened thread deliberately stays on screen while the new
      // one is fetched (blanking the pane would be a bigger jolt than the
      // wait); ThreadReader marks the wait with its own loading pill instead.
      void trackReader(
        api
          .openThread(accountId, threadId)
          .then((result) => {
            if (accountId !== selectedAccountIdRef.current) return
            setOpenedThread(result)
            if (result.thread.unread) void api.setThreadRead(accountId, threadId, true)
          })
          .catch((e) => console.error('open failed', e)),
      )
    },
    [trackReader],
  )

  useEffect(() => {
    reloadAccounts()
    reloadUnread()
    void api.getSettings().then((s) => {
      setSettings(s)
      applyAccent(s.accent)
      applyUiScale(s.uiScale)
    })
    void api.getDefaultMailApp().then(setDefaultMailApp)
    void api.listTransfers().then(setTransfers)
    const offStore = onStoreChanged((ev) => {
      if (ev.scope === 'accounts') reloadAccounts()
      if (ev.scope === 'transfers') void api.listTransfers().then(setTransfers)
      if (ev.scope === 'threads') {
        reloadUnread()
        setSelectedAccountId((cur) => {
          if (ev.accountId === cur && cur !== null) {
            reloadLabels(cur)
            reloadViewCounts(cur)
            // Sync-driven reload: hold the current page, don't reset to 0.
            loadView(cur, viewRef.current, pageRef.current * pageSizeRef.current)
          }
          return cur
        })
      }
      if (ev.scope === 'labels') {
        setSelectedAccountId((cur) => {
          if (ev.accountId === cur && cur !== null) reloadLabels(cur)
          return cur
        })
      }
      if (ev.scope === 'outbox') {
        setSelectedAccountId((cur) => {
          if (ev.accountId === cur && cur !== null) void api.listOutbox(cur).then(setOutbox)
          return cur
        })
      }
      if (ev.scope === 'drafts') {
        setSelectedAccountId((cur) => {
          if (ev.accountId === cur && cur !== null) {
            reloadDrafts(cur)
            reloadViewCounts(cur)
          }
          return cur
        })
      }
      if (ev.scope === 'snoozes') {
        setSelectedAccountId((cur) => {
          if (ev.accountId === cur && cur !== null) {
            if (viewRef.current.kind === 'snoozed') reloadSnoozed(cur)
            reloadViewCounts(cur)
          }
          return cur
        })
      }
      if (ev.scope === 'sync') {
        setSelectedAccountId((cur) => {
          if (ev.accountId === cur && cur !== null) {
            void api.syncStatus(cur).then((s) => {
              if (cur === selectedAccountIdRef.current) setBackfillDone(s.backfillDone)
            })
          }
          return cur
        })
      }
    })
    const offOpen = onOpenThread(({ accountId, threadId }) => {
      setSelectedAccountId(accountId)
      // open after the account's threads load; openThreadById guards account itself
      setTimeout(() => openThreadById(accountId, threadId), 300)
    })
    const offPane = onPaneChanged((next) => {
      setPane(next)
      // A fresh switch away from a stuck pane clears any stale fallback banner.
      setPaneFallback((cur) => (cur && cur.pane !== next ? null : cur))
    })
    const offPaneFallback = onPaneFallback((pane, url, message) => setPaneFallback({ pane, url, message }))
    // mailto: link from the OS (single-instance second-instance/open-url, or
    // first launch) — main already parsed + escaped it; seed the composer on
    // whatever account is active, same path as reply/forward/new-compose.
    const offMailto = onMailtoSeed((seed) => openComposer(seed))
    // A cross-account copy finished — confirm the outcome (the pending strip
    // otherwise just vanishes) and the target inbox has already been refreshed.
    const offTransferDone = onTransferDone(({ subject, targetEmail }) =>
      setToast(t('transfer.copied', { subject, email: targetEmail })),
    )
    return () => {
      offStore()
      offOpen()
      offPane()
      offPaneFallback()
      offMailto()
      offTransferDone()
    }
  }, [reloadAccounts, reloadLabels, reloadDrafts, reloadSnoozed, reloadViewCounts, loadView, reloadUnread, openThreadById, openComposer, t])

  // Keep the OS taskbar badge in sync with the aggregate unread total. Same
  // source of truth as the in-app badge (aggregateUnreadBadge honors each
  // account's badgeEnabled toggle).
  useEffect(() => {
    const total = aggregateUnreadBadge(accounts, unreadCounts)
    void api.setBadge(total, renderBadgeIcon(total))
  }, [accounts, unreadCounts])

  // The main process fires this when a notification is shown; play the
  // account's chosen tone. DND/quiet-hours and mute are already enforced in the
  // main-process notifier, so anything that arrives here should sound.
  useEffect(() => onNotificationSound((id) => playSound(id)), [])

  useEffect(() => {
    if (!outbox.some((o) => o.state === 'pending' && o.nextAttemptAt > Date.now())) return
    const t = setInterval(() => setNowTick(Date.now()), 1000)
    return () => clearInterval(t)
  }, [outbox])

  useEffect(() => {
    setThreads([])
    setOpenedThread(null)
    setOutbox([])
    setBackfillDone(false)
    setLabels([])
    setDrafts([])
    setSnoozed([])
    setView({ kind: 'inbox' })
    setPage(0)
    setTotal(0)
    if (selectedAccountId !== null) {
      loadView(selectedAccountId, { kind: 'inbox' }, 0)
      reloadLabels(selectedAccountId)
      reloadViewCounts(selectedAccountId)
      void api.refreshInbox(selectedAccountId).catch((e) => console.error('refresh failed', e))
      void api.listOutbox(selectedAccountId).then((o) => {
        if (selectedAccountId === selectedAccountIdRef.current) setOutbox(o)
      })
      void api.syncStatus(selectedAccountId).then((s) => {
        if (selectedAccountId === selectedAccountIdRef.current) setBackfillDone(s.backfillDone)
      })
    }
  }, [selectedAccountId, loadView, reloadLabels, reloadViewCounts])

  // Inbox type changes the server-side ordering, so reload the inbox from page 0
  // when it flips (only while the inbox is the active view).
  useEffect(() => {
    if (selectedAccountId !== null && viewRef.current.kind === 'inbox') {
      setPage(0)
      loadView(selectedAccountId, { kind: 'inbox' }, 0)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [settings.inboxType])

  // Selection is scoped to the current *page* of the current list: clear it
  // on view/label/query/account change, and also on page change — otherwise
  // ids selected on one page silently survive into a bulk action (or a
  // select-all) run from another page.
  useEffect(() => {
    setSelectedIds(new Set())
    setAnchorId(null)
  }, [view, selectedAccountId, page])

  useEffect(() => {
    if (!toast) return
    const id = setTimeout(() => {
      setToast(null)
      setToastUndo(null)
    }, 3500)
    return () => clearTimeout(id)
  }, [toast])

  // Raise a toast carrying an Undo button. `run` fires at most once: pressing
  // Undo clears the toast, which removes the button with it.
  const offerUndo = (message: string, run: () => void): void => {
    setToast(message)
    setToastUndo(() => run)
  }

  const runUndo = (): void => {
    const run = toastUndo
    setToast(null)
    setToastUndo(null)
    run?.()
  }

  // File-manager multi-select. 'toggle' = plain checkbox / ctrl-click (flips one
  // row, moves the anchor). 'range' = shift-click (selects anchor..target in the
  // current visible order, additively, without moving the anchor). The pure
  // reducer handles the no-anchor / anchor-fell-off-page fallbacks.
  const selectThread = useCallback((threadId: string, mode: 'toggle' | 'range') => {
    const orderedIds = groupThreads(
      threadsRef.current,
      viewRef.current.kind === 'inbox' ? inboxTypeRef.current : 'default',
    ).flatMap((g) => g.items.map((t) => t.id))
    const result = nextSelection({
      orderedIds,
      selected: selectedIdsRef.current,
      anchorId: anchorIdRef.current,
      targetId: threadId,
      mode,
    })
    setSelectedIds(result.selected)
    setAnchorId(result.anchorId)
  }, [])

  const toggleSelectAll = () => {
    // Select-all/none has no single acted-on row, so it leaves no range anchor.
    setAnchorId(null)
    setSelectedIds((cur) => {
      const allSelected = threads.length > 0 && threads.every((t) => cur.has(t.id))
      return allSelected ? new Set() : new Set(threads.map((t) => t.id))
    })
  }

  // Paginated views only: inbox + label (which covers ARCHIVE/system labels
  // too, since those are all `{ kind: 'label' }`). Search/drafts/snoozed
  // don't paginate (brief), so their page/total are left inert and unused.
  const isPaginatedView = view.kind === 'inbox' || view.kind === 'label'
  const goToPage = (next: number) => {
    if (selectedAccountId === null || next < 0) return
    setPage(next)
    loadView(selectedAccountId, view, next * settings.pageSize)
  }
  const hasPrevPage = isPaginatedView && page > 0
  const hasNextPage = isPaginatedView && (page + 1) * settings.pageSize < total

  const refreshView = () => {
    if (selectedAccountId === null) return
    const kind = refreshKindFor(view, labels)
    // trackRefresh spins the toolbar's refresh icon for the whole Gmail round
    // trip, so a refresh that turns up nothing new still looks like it ran.
    if (kind === 'inbox') void trackRefresh(api.refreshInbox(selectedAccountId))
    else if (kind === 'label' && view.kind === 'label') void trackRefresh(api.refreshLabel(selectedAccountId, view.labelId))
    else if (view.kind === 'drafts') void trackRefresh(api.refreshDrafts(selectedAccountId))
    else if (view.kind === 'snoozed') reloadSnoozed(selectedAccountId)
    // Synthetic system views (ARCHIVE/ALL) and other non-fetchable system
    // labels (STARRED/SENT) have no Gmail refresh endpoint — reload from the
    // local store only, holding the current page. Search is unpaginated
    // (offset unused).
    else loadView(selectedAccountId, view, view.kind === 'label' ? pageRef.current * pageSizeRef.current : 0)
  }

  const runBulk = (action: BulkAction) => {
    const ids = [...selectedIds]
    if (ids.length === 0) return // zero-selected no-op guard
    if (selectedAccountId === null) return
    const accountId = selectedAccountId

    // markRead keeps every row in place — patch them read optimistically and
    // reconcile on the store broadcast; restore the snapshot if the call throws.
    if (action === 'markRead') {
      const idSet = new Set(ids)
      const snapshot = threadsRef.current
      setThreads((cur) => cur.map((t) => (idSet.has(t.id) ? { ...t, unread: false } : t)))
      setSelectedIds(new Set())
      setAnchorId(null)
      void api
        .bulkModify(accountId, ids, action)
        .then((result) => setToast(bulkToastMessage(action, result.ok.length, ids.length, t)))
        .catch(() => {
          setThreads((cur) => (snapshot.every((r) => cur.some((x) => x.id === r.id)) ? snapshot : cur))
          setToast(t('toast.bulkFailed'))
        })
      return
    }

    // archive / trash remove the selected rows from the current view.
    optimisticRemoveMany(
      ids,
      (id) => api.bulkModify(id, ids, action),
      (result) => {
        setSelectedIds(new Set())
        setAnchorId(null)
        setToast(bulkToastMessage(action, result.ok.length, ids.length, t))
      },
      t('toast.bulkFailed'),
    )
  }

  // Feeds the search dropdown only. Deliberately leaves `view` and `threads`
  // alone: typing in the box must not filter the list the user is looking at —
  // the list changes when the search is committed (searchSubmit).
  const suggestSearch = (query: string, limit: number): Promise<ThreadRow[]> => {
    if (selectedAccountId === null) return Promise.resolve([])
    return api.searchLocal(selectedAccountId, query, limit).catch(() => [])
  }
  const searchSubmit = (query: string) => {
    if (selectedAccountId === null) return
    const accountId = selectedAccountId
    setView({ kind: 'search', query })
    setRemoteBusy(true)
    void Promise.all([api.searchLocal(accountId, query), api.searchRemote(accountId, query)])
      .then(([local, remote]) => {
        if (accountId !== selectedAccountIdRef.current) return
        const seen = new Set(local.map((t) => t.id))
        setThreads([...local, ...remote.threads.filter((t) => !seen.has(t.id))])
        // Say so rather than presenting a truncated result set as complete.
        if (remote.capped) setToast(t('toast.searchCapped'))
      })
      .catch((e) => console.error('remote search failed', e))
      .finally(() => setRemoteBusy(false))
  }
  const clearSearch = () => {
    setView({ kind: 'inbox' })
    if (selectedAccountId !== null) reloadThreads(selectedAccountId)
  }

  const selectView = (v: View) => {
    if (selectedAccountId === null) return
    const accountId = selectedAccountId
    setView(v)
    setOpenedThread(null)
    setPage(0)
    loadView(accountId, v, 0)
    if (v.kind === 'label') {
      const isUserLabel = labels.some((l) => l.id === v.labelId && l.type === 'user')
      if (v.labelId === 'SPAM' || v.labelId === 'TRASH' || isUserLabel)
        void trackRefresh(api.refreshLabel(accountId, v.labelId))
    }
    if (v.kind === 'drafts') void trackRefresh(api.refreshDrafts(accountId))
  }

  const addAccount = async () => {
    setBusy(true)
    try {
      await api.addAccount()
    } catch (e) {
      alert(t('error.addAccount', { error: String(e) }))
    } finally {
      setBusy(false)
    }
  }

  // Accounts Google has disconnected. Drives the permanent bar AND the modal —
  // neither is derived from the other, so dismissing the modal never hides the bar.
  const brokenAccounts = disconnectedAccounts(accounts)

  // Raw attempt: resolves with the outcome so ReconnectDialog can render the
  // failure inline on the offending row and stay open.
  const reconnectAccount = useCallback((accountId: number) => api.reconnectAccount(accountId), [])

  // Same attempt from the bar or the account switcher, where there is no row to
  // put an error on — report the failure as a toast instead of swallowing it.
  // The ref guard matters because neither of those buttons disables itself:
  // without it a double-click would open two consent tabs for one account.
  const reconnectInFlight = useRef(false)
  const reconnectAccountWithToast = useCallback(
    async (accountId: number) => {
      if (reconnectInFlight.current) return
      reconnectInFlight.current = true
      try {
        const message = reconnectErrorMessage(await api.reconnectAccount(accountId), t)
        if (message) setToast(message)
      } finally {
        reconnectInFlight.current = false
      }
    },
    [t],
  )

  // "Later": remember the accounts that are broken right now, so the modal stays
  // shut until a DIFFERENT account drops out.
  const dismissReconnectDialog = useCallback(() => {
    setPromptedReconnect((prev) => {
      const next = new Set(prev)
      for (const a of disconnectedAccounts(accounts)) next.add(a.id)
      return next
    })
    setReconnectDialogOpen(false)
  }, [accounts])

  // Raise the modal as soon as an account we have not prompted for goes bad.
  useEffect(() => {
    if (shouldPromptReconnect(accounts, promptedReconnect)) setReconnectDialogOpen(true)
  }, [accounts, promptedReconnect])

  // Everything is connected again — close the modal and forget the prompt set so
  // a future disconnect prompts afresh.
  const brokenCount = brokenAccounts.length
  useEffect(() => {
    if (brokenCount > 0) return
    setReconnectDialogOpen(false)
    setPromptedReconnect((prev) => (prev.size === 0 ? prev : new Set()))
  }, [brokenCount])

  const openThread = (threadId: string) => {
    if (selectedAccountId === null) return
    openThreadById(selectedAccountId, threadId)
  }

  const withAccount = (fn: (accountId: number) => Promise<void>) => {
    if (selectedAccountId === null) return
    void fn(selectedAccountId).catch((e) => alert(t('error.action', { error: String(e) })))
  }

  // Gmail's drafts.delete is permanent — a discarded draft does not land in
  // Trash — so this asks first, the same guard template deletion uses.
  const deleteDraft = (draftId: string, subject: string): void => {
    const named = subject || t('common.noSubject')
    if (!window.confirm(t('drafts.deleteConfirm', { subject: named }))) return
    // A composer still holding this draft would keep autosaving against an id
    // that no longer exists, and those saves fail silently — so close it.
    if (composer?.seed?.draftId === draftId) setComposer(null)
    withAccount(async (acc) => {
      await api.discardDraft(acc, draftId)
      setToast(t('drafts.deleted'))
    })
  }

  // Removal animation window (ms), matched to the `.thread-removing` keyframe in
  // index.css. Collapses to 0 under reduced motion so the row leaves instantly.
  const removeAnimMs = () =>
    window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 140

  const withoutIds = (set: Set<string>, ids: Iterable<string>) => {
    const next = new Set(set)
    for (const id of ids) next.delete(id)
    return next
  }

  // Optimistic removal: drop a thread from the current list immediately (with a
  // fade+collapse animation) while its Gmail call runs in the background. The
  // success path needs nothing further — the store broadcast reloads the list
  // from the DB, which already matches. On failure we cancel the pending commit,
  // re-insert the row at its original position, and toast.
  const optimisticRemove = (
    threadId: string,
    call: (accountId: number) => Promise<unknown>,
    errorMsg: string,
  ) => {
    if (selectedAccountId === null) return
    const accountId = selectedAccountId
    const idx = threadsRef.current.findIndex((t) => t.id === threadId)
    if (idx === -1) return
    const row = threadsRef.current[idx]

    setOpenedThread((cur) => (cur?.thread.id === threadId ? null : cur))
    setRemovingIds((cur) => new Set(cur).add(threadId))
    const timer = setTimeout(() => {
      setThreads((cur) => cur.filter((t) => t.id !== threadId))
      setRemovingIds((cur) => withoutIds(cur, [threadId]))
    }, removeAnimMs())

    void call(accountId)
      .then((r) => {
        // Applied locally but not yet at Gmail (offline): say so rather than
        // letting the row quietly disappear as if the server agreed.
        if (wasQueued(r)) setToast(t('toast.queuedOffline'))
      })
      .catch(() => {
      clearTimeout(timer)
      setRemovingIds((cur) => withoutIds(cur, [threadId]))
      setThreads((cur) => {
        if (cur.some((t) => t.id === threadId)) return cur
        const restored = [...cur]
        restored.splice(Math.min(idx, restored.length), 0, row)
        return restored
      })
        setToast(errorMsg)
      })
  }

  // Bulk optimistic removal: one Gmail call over a set of ids. On success the
  // caller's onSuccess runs (selection clear + toast) and the store broadcast
  // reload reconciles any partial failures (still-present rows reappear). A
  // total throw rolls the whole set back to the pre-action snapshot + toast.
  const optimisticRemoveMany = <T,>(
    ids: string[],
    call: (accountId: number) => Promise<T>,
    onSuccess: (result: T) => void,
    errorMsg: string,
  ) => {
    if (selectedAccountId === null) return
    const accountId = selectedAccountId
    const idSet = new Set(ids)
    const snapshot = threadsRef.current
    if (!snapshot.some((t) => idSet.has(t.id))) return

    setOpenedThread((cur) => (cur && idSet.has(cur.thread.id) ? null : cur))
    setRemovingIds((cur) => {
      const next = new Set(cur)
      for (const id of ids) next.add(id)
      return next
    })
    const timer = setTimeout(() => {
      setThreads((cur) => cur.filter((t) => !idSet.has(t.id)))
      setRemovingIds((cur) => withoutIds(cur, ids))
    }, removeAnimMs())

    void call(accountId)
      .then((result) => onSuccess(result))
      .catch(() => {
        clearTimeout(timer)
        setRemovingIds((cur) => withoutIds(cur, ids))
        setThreads((cur) => (snapshot.every((r) => cur.some((t) => t.id === r.id)) ? cur : snapshot))
        setToast(errorMsg)
      })
  }

  // Optimistic in-place patch for toggles (read/star/labels): apply `patch` to
  // the row and the open reader now, run the call in the background, restore the
  // pre-patch snapshot + toast on failure.
  const optimisticPatch = (
    threadId: string,
    patch: (t: ThreadRow) => ThreadRow,
    call: (accountId: number) => Promise<unknown>,
    errorMsg: string,
  ) => {
    if (selectedAccountId === null) return
    const accountId = selectedAccountId
    const prevRow = threadsRef.current.find((t) => t.id === threadId)
    const prevOpened = openedThread?.thread.id === threadId ? openedThread : null

    setThreads((cur) => cur.map((t) => (t.id === threadId ? patch(t) : t)))
    setOpenedThread((cur) => (cur?.thread.id === threadId ? { ...cur, thread: patch(cur.thread) } : cur))

    void call(accountId)
      .then((r) => {
        if (wasQueued(r)) setToast(t('toast.queuedOffline'))
      })
      .catch(() => {
        if (prevRow) setThreads((cur) => cur.map((t) => (t.id === threadId ? prevRow : t)))
        if (prevOpened) setOpenedThread((cur) => (cur?.thread.id === threadId ? prevOpened : cur))
        setToast(errorMsg)
      })
  }

  /**
   * Offer to undo a label mutation that was just applied to a thread. The undo is
   * the inverse delta through the same thread:setLabels endpoint, so putting a
   * thread back is an ordinary server action whose broadcast reloads the list —
   * no local re-insertion needed. When the inverse would change nothing (the
   * thread already lacked the label the action removed) the message is shown
   * without an Undo button rather than offering a no-op.
   */
  const offerLabelUndo = (message: string, threadId: string, before: string[], applied: LabelDelta) => {
    if (selectedAccountId === null) return
    const accountId = selectedAccountId
    const inverse = inverseDelta(before, applied)
    if (isEmptyDelta(inverse)) {
      setToast(message)
      return
    }
    offerUndo(message, () => {
      void api
        .setThreadLabels(accountId, threadId, inverse.add, inverse.remove)
        .catch(() => setToast(t('toast.undoFailed')))
    })
  }

  // The labels a thread carries right now, for computing an undo's inverse. Reads
  // the live list ref so it reflects any optimistic patch already applied.
  const labelsOf = (threadId: string): string[] | null =>
    threadsRef.current.find((r) => r.id === threadId)?.labelIds ?? null

  const archive = (threadId: string) => {
    const before = labelsOf(threadId)
    if (before) offerLabelUndo(t('toast.archived'), threadId, before, { add: [], remove: ['INBOX'] })
    optimisticRemove(threadId, (accountId) => api.archiveThread(accountId, threadId), t('toast.archiveFailed'))
  }

  // Trash is the one action with no invertible label delta: the backend calls
  // Gmail's trash endpoint and drops the local rows, so undo goes through
  // untrash + a re-fetch.
  const trash = (threadId: string) => {
    if (selectedAccountId !== null) {
      const accountId = selectedAccountId
      offerUndo(t('toast.trashed'), () => {
        void api.untrashThread(accountId, threadId).catch(() => setToast(t('toast.undoFailed')))
      })
    }
    optimisticRemove(threadId, (accountId) => api.trashThread(accountId, threadId), t('toast.trashFailed'))
  }

  const reportSpam = (threadId: string) => {
    const before = labelsOf(threadId)
    if (before) offerLabelUndo(t('toast.spam'), threadId, before, { add: ['SPAM'], remove: ['INBOX'] })
    else setToast(t('toast.spam'))
    optimisticRemove(threadId, (accountId) => api.reportSpam(accountId, threadId), t('toast.spamFailed'))
  }

  const mute = (threadId: string) => {
    const before = labelsOf(threadId)
    if (before) offerLabelUndo(t('toast.muted'), threadId, before, { add: ['MUTE'], remove: ['INBOX'] })
    else setToast(t('toast.muted'))
    optimisticRemove(threadId, (accountId) => api.muteThread(accountId, threadId), t('toast.muteFailed'))
  }

  // '+' / '-' set an absolute state (Gmail semantics), not a toggle. The list now
  // draws an importance marker, so the row is patched optimistically and rolled
  // back on failure like the other label toggles.
  const setImportant = (threadId: string, important: boolean) => {
    if (selectedAccountId === null) return
    const before = labelsOf(threadId)
    const message = important ? t('toast.important') : t('toast.notImportant')
    if (before) {
      offerLabelUndo(message, threadId, before, {
        add: important ? ['IMPORTANT'] : [],
        remove: important ? [] : ['IMPORTANT'],
      })
    } else setToast(message)
    optimisticPatch(
      threadId,
      (r) => ({
        ...r,
        labelIds: important
          ? [...r.labelIds.filter((id) => id !== 'IMPORTANT'), 'IMPORTANT']
          : r.labelIds.filter((id) => id !== 'IMPORTANT'),
      }),
      (accountId) => api.setThreadImportant(accountId, threadId, important),
      t('toast.importantFailed'),
    )
  }

  // Shift+Delete (outlook scheme). True skip-Trash deletion needs the full
  // https://mail.google.com/ OAuth scope — this app's gmail.modify scope
  // (src/main/auth/oauth.ts) cannot call threads.delete, by Google's own
  // scope definition. Deliberate decision (wave-3 plan, scope conclusion #1):
  // keep the narrow scope and route the chord to a confirmed trash; the
  // confirm text tells the user exactly that. Already-trashed threads are a
  // silent no-op — there is nothing left to move.
  const deleteForever = (thread: ThreadRow) => {
    if (thread.labelIds.includes('TRASH')) return
    if (!confirm(t('confirm.deleteForever'))) return
    trash(thread.id)
  }

  const printOpenThread = () => {
    if (!openedThread) return
    void api
      .printThread(buildPrintDocument(openedThread.thread, openedThread.messages, t))
      .catch((e) => alert(t('error.action', { error: String(e) })))
  }

  // Read state is Gmail's UNREAD label, but the local row models it as a boolean,
  // so the undo is the same call with the previous value rather than a delta.
  const offerReadUndo = (threadId: string, nowRead: boolean, wasUnread: boolean) => {
    if (selectedAccountId === null) return
    const accountId = selectedAccountId
    offerUndo(nowRead ? t('toast.markedRead') : t('toast.markedUnread'), () => {
      void api.setThreadRead(accountId, threadId, !wasUnread).catch(() => setToast(t('toast.undoFailed')))
    })
  }

  const toggleRead = (thread: ThreadRow) => {
    offerReadUndo(thread.id, thread.unread, thread.unread)
    optimisticPatch(
      thread.id,
      (r) => ({ ...r, unread: !r.unread }),
      (accountId) => api.setThreadRead(accountId, thread.id, thread.unread),
      t('toast.readFailed'),
    )
  }

  // Shortcut target for Shift+I / Shift+U (Ctrl+Q / Ctrl+U): explicit
  // read-state on the OPEN thread, unlike toggleRead's row-hover flip.
  const markOpenedRead = (read: boolean) => {
    const threadId = openedThread?.thread.id
    if (!threadId) return
    offerReadUndo(threadId, read, openedThread?.thread.unread ?? !read)
    optimisticPatch(
      threadId,
      (r) => ({ ...r, unread: !read }),
      (accountId) => api.setThreadRead(accountId, threadId, read),
      t('toast.readFailed'),
    )
  }

  const toggleStar = (thread: ThreadRow) => {
    const willStar = !thread.labelIds.includes('STARRED')
    offerLabelUndo(
      willStar ? t('toast.starred') : t('toast.unstarred'),
      thread.id,
      thread.labelIds,
      { add: willStar ? ['STARRED'] : [], remove: willStar ? [] : ['STARRED'] },
    )
    optimisticPatch(
      thread.id,
      (r) => ({
        ...r,
        labelIds: willStar ? [...r.labelIds, 'STARRED'] : r.labelIds.filter((id) => id !== 'STARRED'),
      }),
      (accountId) => api.setThreadStarred(accountId, thread.id, willStar),
      t('toast.starFailed'),
    )
  }

  const setThreadLabels = (add: string[], remove: string[]) => {
    const threadId = openedThread?.thread.id
    if (!threadId) return
    const before = openedThread?.thread.labelIds ?? labelsOf(threadId)
    if (before) offerLabelUndo(t('toast.labelsChanged'), threadId, before, { add, remove })
    optimisticPatch(
      threadId,
      (r) => ({
        ...r,
        labelIds: [...r.labelIds.filter((id) => !remove.includes(id)), ...add].filter(
          (id, i, arr) => arr.indexOf(id) === i,
        ),
      }),
      (accountId) => api.setThreadLabels(accountId, threadId, add, remove),
      t('toast.labelFailed'),
    )
  }

  const createLabel = (name: string, colorBg?: string, colorText?: string) =>
    withAccount((accountId) => api.createLabel(accountId, name, colorBg, colorText))

  const renameLabel = (label: LabelRow, name: string) =>
    withAccount((accountId) => {
      if (label.color) {
        const paletteEntry = GMAIL_LABEL_COLORS.find((c) => c.bg === label.color)
        return api.updateLabel(accountId, label.id, name, paletteEntry?.bg, paletteEntry?.text)
      }
      return api.updateLabel(accountId, label.id, name)
    })

  const setLabelColor = (label: LabelRow, colorBg: string | null, colorText: string | null) =>
    withAccount((accountId) => api.updateLabel(accountId, label.id, label.name, colorBg ?? undefined, colorText ?? undefined))

  const deleteLabel = (label: LabelRow) => withAccount((accountId) => api.deleteLabel(accountId, label.id))

  const dropOnLabel = (labelId: string, threadId: string) => {
    const removeLabel = view.kind === 'inbox' ? 'INBOX' : view.kind === 'label' ? view.labelId : null
    // 'ALL' and 'ARCHIVE' are synthetic views, not real Gmail labels — never
    // attempt to remove them from a thread.
    const removeReal = removeLabel && removeLabel !== 'ALL' && removeLabel !== 'ARCHIVE' ? removeLabel : null
    const before = labelsOf(threadId)
    const label = labels.find((l) => l.id === labelId)
    if (before) {
      offerLabelUndo(t('toast.movedTo', { name: label?.name ?? labelId }), threadId, before, {
        add: [labelId],
        remove: removeReal ? [removeReal] : [],
      })
    }
    optimisticRemove(
      threadId,
      (accountId) => api.moveThread(accountId, threadId, labelId, removeReal),
      t('toast.moveFailed'),
    )
  }

  // Executes a Move-to pick. Spam goes through the dedicated reportSpam
  // action (+SPAM −INBOX); everything else through thread:move, removing the
  // current view's label like dropOnLabel does (never the synthetic
  // ALL/ARCHIVE views). Any move takes the thread out of the current view,
  // so the reader closes.
  const moveOpenThreadTo = (threadId: string, target: MoveTarget) => {
    const message = t('toast.movedTo', { name: target.name })
    const before = labelsOf(threadId)
    const removeForUndo = view.kind === 'inbox' ? 'INBOX' : view.kind === 'label' ? view.labelId : null
    const removeRealForUndo =
      removeForUndo && removeForUndo !== 'ALL' && removeForUndo !== 'ARCHIVE' ? removeForUndo : null
    if (!before) setToast(message)
    else if (target.kind === 'spam') {
      offerLabelUndo(message, threadId, before, { add: ['SPAM'], remove: ['INBOX'] })
    } else if (target.id === 'TRASH') {
      // A move to Trash goes through the trash endpoint (moveThread routes it
      // there), so its undo is untrash, not a label delta.
      if (selectedAccountId !== null) {
        const accountId = selectedAccountId
        offerUndo(message, () => {
          void api.untrashThread(accountId, threadId).catch(() => setToast(t('toast.undoFailed')))
        })
      }
    } else {
      offerLabelUndo(message, threadId, before, {
        add: [target.id],
        remove: removeRealForUndo ? [removeRealForUndo] : [],
      })
    }
    const call =
      target.kind === 'spam'
        ? (accountId: number) => api.reportSpam(accountId, threadId)
        : (accountId: number) => {
            const removeLabel = view.kind === 'inbox' ? 'INBOX' : view.kind === 'label' ? view.labelId : null
            const removeReal = removeLabel && removeLabel !== 'ALL' && removeLabel !== 'ARCHIVE' ? removeLabel : null
            return api.moveThread(accountId, threadId, target.id, removeReal)
          }
    optimisticRemove(threadId, call, t('toast.moveFailed'))
  }

  const selectedAccount = accounts.find((a) => a.id === selectedAccountId) ?? null

  // Cross-account copy: shared by the account-switcher menu rows and the drag
  // drop bar. Kicks off the transfer and shows a one-line toast; the bottom-
  // left transfer strip then takes over the progress reporting.
  const copyThread = (targetAccountId: number, payload: { accountId: number; threadId: string }) => {
    const target = accounts.find((a) => a.id === targetAccountId)
    if (!target) return
    if (!confirm(t('transfer.confirm', { email: target.email }))) return
    void api.transferThread(payload.accountId, payload.threadId, targetAccountId)
    setToast(t('transfer.copying', { email: target.email }))
  }

  const copyLabelToAccount = async (targetAccountId: number, payload: { accountId: number; labelId: string; labelName: string }) => {
    if (payload.accountId === targetAccountId) return
    const target = accounts.find((a) => a.id === targetAccountId)
    const email = target?.email ?? ''
    const { toImport, toApply } = await api.previewLabelCopy(payload.accountId, payload.labelId, targetAccountId)
    if (toImport + toApply === 0) {
      setToast(t('labelCopy.nothing'))
      return
    }
    const message =
      toImport > 0 && toApply > 0
        ? t('labelCopy.confirmBoth', { count: toImport, applyCount: toApply, email })
        : toImport > 0
          ? t('labelCopy.confirmImport', { count: toImport, email })
          : t('labelCopy.confirmLabel', { count: toApply, email })
    if (!confirm(message)) return
    await api.startLabelCopy(payload.accountId, payload.labelId, payload.labelName, targetAccountId)
    setToast(t('transfer.copying', { email }))
  }

  const labelMenuActionsFor = (label: LabelRow): LabelMenuActions => ({
    setColor: (bg, text) =>
      withAccount((accountId) => api.updateLabel(accountId, label.id, label.name, bg ?? undefined, text ?? undefined)),
    setListVisibility: (v) =>
      withAccount((accountId) => api.updateLabelVisibility(accountId, label.id, v, label.messageListVisibility)),
    setMessageVisibility: (v) =>
      withAccount((accountId) => api.updateLabelVisibility(accountId, label.id, label.labelListVisibility, v)),
    rename: () => {
      const n = prompt(t('labels.renamePrompt'), label.name)
      if (n?.trim()) renameLabel(label, n.trim())
    },
    addSublabel: (parentName) => {
      const n = prompt(t('ctx.label.sublabelPrompt'), '')
      if (n?.trim()) createLabel(`${parentName}/${n.trim()}`)
    },
    remove: () => {
      if (confirm(t('labels.deleteConfirm', { name: label.name }))) deleteLabel(label)
    },
    share: (targetAccountId) =>
      void copyLabelToAccount(targetAccountId, { accountId: selectedAccountId ?? -1, labelId: label.id, labelName: label.name }),
  })

  const reply = (msg: MessageRow, all: boolean) => {
    if (!openedThread || !selectedAccount) return
    openComposer(replyDraft(msg, openedThread.thread, selectedAccount.email, all, aliases))
  }

  const forward = (msg: MessageRow) =>
    withAccount(async (accountId) => {
      const attachments = await Promise.all(
        msg.attachments.map(async (a) => ({
          filename: a.filename,
          mimeType: a.mimeType,
          contentBase64: await api.getAttachment(accountId, msg.id, a.attachmentId),
        })),
      )
      openComposer({ ...forwardSeed(msg), attachments })
    })

  // Reply/forward from any row: load the thread, act on its latest message.
  const replyToThread = (threadId: string, all: boolean) =>
    withAccount(async (accountId) => {
      const res = await api.openThread(accountId, threadId)
      const last = res.messages[res.messages.length - 1]
      if (!last) return
      const acct = accounts.find((a) => a.id === accountId)
      openComposer(replyDraft(last, res.thread, acct?.email ?? '', all, aliases))
    })

  const forwardThread = (threadId: string) =>
    withAccount(async (accountId) => {
      const res = await api.openThread(accountId, threadId)
      const last = res.messages[res.messages.length - 1]
      if (!last) return
      const attachments = await Promise.all(
        last.attachments.map(async (at) => ({
          filename: at.filename,
          mimeType: at.mimeType,
          contentBase64: await api.getAttachment(accountId, last.id, at.attachmentId),
        })),
      )
      openComposer({ ...forwardSeed(last), attachments })
    })

  const searchFromSender = (email: string) => searchSubmit(`from:${email}`)

  // threadId-parameterized variants of the reader-bound move/label helpers.
  const moveThreadTo = (thread: ThreadRow, target: MoveTarget) => {
    setToast(t('toast.movedTo', { name: target.name }))
    const call =
      target.kind === 'spam'
        ? (accountId: number) => api.reportSpam(accountId, thread.id)
        : (accountId: number) => {
            const removeLabel = view.kind === 'inbox' ? 'INBOX' : view.kind === 'label' ? view.labelId : null
            const removeReal = removeLabel && removeLabel !== 'ALL' && removeLabel !== 'ARCHIVE' ? removeLabel : null
            return api.moveThread(accountId, thread.id, target.id, removeReal)
          }
    optimisticRemove(thread.id, call, t('toast.moveFailed'))
  }

  const setLabelsForThread = (threadId: string, add: string[], remove: string[]) =>
    optimisticPatch(
      threadId,
      (r) => ({
        ...r,
        labelIds: [...r.labelIds.filter((id) => !remove.includes(id)), ...add].filter((id, i, arr) => arr.indexOf(id) === i),
      }),
      (accountId) => api.setThreadLabels(accountId, threadId, add, remove),
      t('toast.labelFailed'),
    )

  const sendMail = (payload: ComposePayload) =>
    withAccount((accountId) => api.send(accountId, payload))

  // Optimistic local update + persist. Signature keystrokes are debounced; every
  // other change (pills, toggles, accent) persists immediately.
  const changeSettings = (partial: Partial<Settings>) => {
    setSettings((cur) => ({ ...cur, ...partial }))
    if (partial.accent) applyAccent(partial.accent)
    if (partial.uiScale) applyUiScale(partial.uiScale)
    const onlySignature = Object.keys(partial).length === 1 && 'signature' in partial
    if (onlySignature) {
      if (signaturePersistTimer.current) clearTimeout(signaturePersistTimer.current)
      pendingSignatureRef.current = partial
      signaturePersistTimer.current = setTimeout(() => {
        pendingSignatureRef.current = null
        void api.setSettings(partial)
      }, 400)
    } else {
      void api.setSettings(partial)
    }
  }

  // "Set as default mail app": main applies + re-checks isDefaultProtocolClient,
  // so the button label always reflects the real OS state, not an optimistic guess.
  const setAsDefaultMailApp = () => {
    void api.setDefaultMailApp().then(setDefaultMailApp)
  }

  // Flush any pending debounced signature write on unmount so a quick edit
  // followed by navigating away (e.g. closing settings) isn't silently dropped.
  useEffect(() => {
    return () => {
      if (signaturePersistTimer.current) clearTimeout(signaturePersistTimer.current)
      if (pendingSignatureRef.current) void api.setSettings(pendingSignatureRef.current)
    }
  }, [])

  // Keep the active account's cached Gmail signature in sync for compose
  // seeding; null (no cache) makes newComposeSeed fall back to the global one.
  // Besides account switches, the load also re-runs when the Settings view is
  // entered or left: saving a signature in Settings updates the main-process
  // cache (gmailSettings:setSignature), so refetching on close is the cheapest
  // way to keep compose seeding current without a dedicated event channel.
  const inSettingsView = view.kind === 'settings'
  useEffect(() => {
    if (selectedAccountId === null) {
      setActiveSignatureCache(null)
      return
    }
    let current = true
    void (async () => {
      // Prefer the live Gmail sendAs signature so a brand-new compose shows the
      // user's real signature even when it was never saved in Settings. Fall
      // back to the per-account cache when the server is unavailable (missing
      // scope / offline / no primary alias).
      const server = await api.getSignature(selectedAccountId).catch(() => null)
      if (!current) return
      if (typeof server === 'string') {
        setActiveSignatureCache(server)
        return
      }
      const cached = await api.getSignatureCache(selectedAccountId).catch(() => null)
      if (current) setActiveSignatureCache(cached)
    })()
    return () => {
      current = false
    }
  }, [selectedAccountId, inSettingsView])

  // Send-as aliases for the active account: read the cache first so the composer
  // can open instantly and offline, then refresh from Gmail in the background
  // (which rewrites the cache in the main process). A scope error or a failure
  // leaves whatever the cache held — never blanks the picker mid-session.
  useEffect(() => {
    if (selectedAccountId === null) {
      setAliases([])
      return
    }
    let current = true
    void (async () => {
      const cached = await api.getSendAsCache(selectedAccountId).catch(() => [])
      if (current && Array.isArray(cached)) setAliases(cached)
      const fresh = await api.listSendAs(selectedAccountId).catch(() => null)
      if (current && Array.isArray(fresh)) setAliases(fresh)
    })()
    return () => {
      current = false
    }
  }, [selectedAccountId])

  // Resolved signature as HTML, shared by compose seeding and the composer's
  // "insert signature" button. Server/cache values are already HTML (the Gmail
  // sendAs alias / WYSIWYG editor store markup); the legacy global signature is
  // plain text, so it is HTML-escaped with newlines turned into <br>.
  // The signature belongs to the address we will send FROM, so the default
  // alias's own signature outranks the primary-alias value the signature cache
  // holds. Null when no alias list is loaded (no scope / offline / consumer
  // account), which leaves the existing cache→legacy ladder untouched.
  const defaultAliasSignature =
    aliases.length > 0
      ? findAlias(aliases, defaultAlias(aliases, selectedAccount?.email ?? ''))?.signature ?? null
      : null
  const sigResolution = resolveSignature({
    server: defaultAliasSignature,
    cache: activeSignatureCache,
    legacy: settings.signature,
  })
  const signatureHtml = !sigResolution.value.trim()
    ? ''
    : sigResolution.source === 'legacy'
      ? sigResolution.value
          .replace(/&/g, '&amp;')
          .replace(/</g, '&lt;')
          .replace(/>/g, '&gt;')
          .replace(/\n/g, '<br>')
      : sigResolution.value

  // Signature is applied only where a brand-new compose is seeded (not reply /
  // forward). Two blank lines precede it so the cursor starts above the block.
  const newComposeSeed = (): ComposeSeed | null =>
    signatureHtml ? { html: `<br><br><div data-signature="1">${signatureHtml}</div>` } : null

  /**
   * A reply to the conversation on screen belongs *in* that conversation (Gmail's
   * inline reply); anything else — a new message, a forward, a reply reached from
   * a list row while another thread is open — stays a floating window.
   */
  const composeIsInline =
    composer !== null &&
    composer.seed?.threadId !== undefined &&
    openedThread !== null &&
    composer.seed.threadId === openedThread.thread.id

  const snooze = (thread: ThreadRow, at: number) =>
    optimisticRemove(thread.id, (id) => api.snoozeThread(id, thread.id, at), t('toast.snoozeFailed'))

  const unsnooze = (threadId: string) =>
    optimisticRemove(threadId, (accountId) => api.unsnoozeThread(accountId, threadId), t('toast.unsnoozeFailed'))

  // "Undo send" (z / Ctrl+Z): cancel the most recent outbox entry still
  // inside its undo window and reopen it in the composer — the exact same
  // path as the toast's Undo button.
  const undoSend = () => {
    const target = undoTarget(outbox, Date.now())
    if (!target) return
    withAccount(async (accountId) => {
      const payload = await api.cancelOutbox(accountId, target.id)
      if (payload) openComposer(payloadToSeed(payload))
    })
  }

  // Keyboard shortcuts (Task 7): one document-level keydown listener, gated
  // by the persisted `shortcuts` setting, dispatching through the pure
  // routeShortcut() router. Registered once (empty deps) and reads the
  // latest state/handlers through a ref so it never fights the search bar's,
  // account menu's, or label menu's own key handling and never re-subscribes
  // on every render.
  const shortcutCtxRef = useRef({
    openedThread,
    composer,
    settings,
    threads,
    view,
    labels,
    cheatSheetOpen,
    moveToOpen,
    shortcutEditorOpen,
    previewOverlayOpen,
    openComposer,
    newComposeSeed,
    openThread,
    archive,
    trash,
    reportSpam,
    mute,
    setImportant,
    deleteForever,
    printOpenThread,
    reply,
    forward,
    toggleStar,
    clearSearch,
    selectView,
    selectedIds,
    selectThread,
    markOpenedRead,
    runBulk,
    snooze,
    outbox,
    undoSend,
    toastUndo,
    runUndo,
  })
  shortcutCtxRef.current = {
    openedThread,
    composer,
    settings,
    threads,
    view,
    labels,
    cheatSheetOpen,
    moveToOpen,
    shortcutEditorOpen,
    previewOverlayOpen,
    openComposer,
    newComposeSeed,
    openThread,
    archive,
    trash,
    reportSpam,
    mute,
    setImportant,
    deleteForever,
    printOpenThread,
    reply,
    forward,
    toggleStar,
    clearSearch,
    selectView,
    selectedIds,
    selectThread,
    markOpenedRead,
    runBulk,
    snooze,
    outbox,
    undoSend,
    toastUndo,
    runUndo,
  }

  // Live two-key sequence prefix (spec: sequences). The Wave-1 tables define
  // no sequences yet, but the engine threads it through from day one.
  const pendingRef = useRef<PendingPrefix | null>(null)

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      const ctx = shortcutCtxRef.current
      const target = e.target as HTMLElement | null
      const tag = target?.tagName
      const inInput = tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || !!target?.isContentEditable
      const chip = ctx.openedThread ? folderChipFor(ctx.view, ctx.openedThread.thread, ctx.labels, t) : null

      const result = routeShortcut(
        {
          key: e.key,
          shiftKey: e.shiftKey,
          ctrlKey: e.ctrlKey,
          metaKey: e.metaKey,
          altKey: e.altKey,
          inInput,
          shortcutsEnabled: ctx.settings.shortcuts,
          scheme: ctx.settings.shortcutScheme,
          overrides: ctx.settings.shortcutOverrides[ctx.settings.shortcutScheme],
          platform: SHORTCUT_PLATFORM,
          now: Date.now(),
          uiState: {
            hasOpenThread: ctx.openedThread !== null,
            canArchive: chip?.kind === 'inbox',
            hasSearchQuery: ctx.view.kind === 'search',
            composerOpen: ctx.composer !== null,
            // Suppresses shortcut routing while any modal-ish overlay sits on
            // top of the thread/list: the keyboard cheat sheet, or the
            // attachment preview opened from ThreadReader (Outlook
            // Backspace/Delete/arrows and Gmail e/#/j/k would otherwise
            // archive/trash/navigate the thread underneath it).
            overlayOpen: ctx.cheatSheetOpen || ctx.previewOverlayOpen || ctx.moveToOpen || ctx.shortcutEditorOpen,
            inSettings: ctx.view.kind === 'settings',
            hasSelection: ctx.selectedIds.size > 0,
            canUndo: ctx.toastUndo !== null || undoTarget(ctx.outbox, Date.now()) !== null,
          },
        },
        pendingRef.current,
      )
      pendingRef.current = result.pending
      if (result.preventDefault) e.preventDefault()
      if (!result.action) return

      switch (result.action) {
        case 'compose':
          ctx.openComposer(ctx.newComposeSeed())
          break
        case 'focusSearch':
          searchInputRef.current?.focus()
          break
        case 'nextThread':
        case 'prevThread': {
          const orderedIds = groupThreads(
            ctx.threads,
            ctx.view.kind === 'inbox' ? ctx.settings.inboxType : 'default',
          ).flatMap((g) => g.items.map((t) => t.id))
          if (orderedIds.length === 0) break
          const curId = ctx.openedThread?.thread.id ?? null
          if (curId === null) {
            if (result.action === 'nextThread') ctx.openThread(orderedIds[0])
            break
          }
          const idx = orderedIds.indexOf(curId)
          if (idx === -1) break
          const nextIdx = result.action === 'nextThread' ? idx + 1 : idx - 1
          if (nextIdx < 0 || nextIdx >= orderedIds.length) break // stay within the current page
          ctx.openThread(orderedIds[nextIdx])
          break
        }
        case 'archive':
          if (ctx.openedThread) ctx.archive(ctx.openedThread.thread.id)
          break
        case 'trash':
          if (ctx.openedThread) ctx.trash(ctx.openedThread.thread.id)
          break
        case 'reply': {
          const msgs = ctx.openedThread?.messages
          const lastMsg = msgs && msgs.length > 0 ? msgs[msgs.length - 1] : null
          if (lastMsg) ctx.reply(lastMsg, false)
          break
        }
        case 'replyAll': {
          const msgs = ctx.openedThread?.messages
          const lastMsg = msgs && msgs.length > 0 ? msgs[msgs.length - 1] : null
          if (lastMsg) ctx.reply(lastMsg, true)
          break
        }
        case 'forward': {
          const msgs = ctx.openedThread?.messages
          const lastMsg = msgs && msgs.length > 0 ? msgs[msgs.length - 1] : null
          if (lastMsg) ctx.forward(lastMsg)
          break
        }
        case 'toggleStar':
          if (ctx.openedThread) ctx.toggleStar(ctx.openedThread.thread)
          break
        case 'reportSpam':
          if (ctx.openedThread) ctx.reportSpam(ctx.openedThread.thread.id)
          break
        case 'mute':
          if (ctx.openedThread) ctx.mute(ctx.openedThread.thread.id)
          break
        case 'markImportant':
          if (ctx.openedThread) ctx.setImportant(ctx.openedThread.thread.id, true)
          break
        case 'markNotImportant':
          if (ctx.openedThread) ctx.setImportant(ctx.openedThread.thread.id, false)
          break
        case 'deleteForever':
          if (ctx.openedThread) ctx.deleteForever(ctx.openedThread.thread)
          break
        case 'moveTo':
          if (ctx.openedThread) setMoveToOpen(true)
          break
        case 'print':
          ctx.printOpenThread()
          break
        case 'syncNow':
          // Tracked like any other Gmail fetch, so the shortcut spins the
          // refresh icon and the activity bar for as long as the sync runs —
          // the toast alone disappears after 3.5s.
          void trackRefresh(api.syncNow())
          setToast(t('toast.syncNow'))
          break
        case 'closeThread':
          setOpenedThread(null)
          break
        case 'clearSearch':
          ctx.clearSearch()
          break
        case 'gotoInbox':
          ctx.selectView({ kind: 'inbox' })
          break
        case 'gotoStarred':
          ctx.selectView({ kind: 'label', labelId: 'STARRED', labelName: t('folder.starred') })
          break
        case 'gotoSnoozed':
          ctx.selectView({ kind: 'snoozed' })
          break
        case 'gotoSent':
          ctx.selectView({ kind: 'label', labelId: 'SENT', labelName: t('folder.sent') })
          break
        case 'gotoDrafts':
          ctx.selectView({ kind: 'drafts' })
          break
        case 'gotoAll':
          ctx.selectView({ kind: 'label', labelId: 'ARCHIVE', labelName: t('folder.archive') })
          break
        case 'selectThread':
          if (ctx.openedThread) ctx.selectThread(ctx.openedThread.thread.id, 'toggle')
          break
        case 'selectAll':
        case 'selectNone':
        case 'selectRead':
        case 'selectUnread': {
          const filter =
            result.action === 'selectAll'
              ? 'all'
              : result.action === 'selectNone'
                ? 'none'
                : result.action === 'selectRead'
                  ? 'read'
                  : 'unread'
          setSelectedIds(selectWhere(ctx.threads, filter))
          // Like the toolbar's select-all: no single acted-on row, no anchor.
          setAnchorId(null)
          break
        }
        case 'markRead':
          // Selection wins (same behavior as the toolbar's bulk button);
          // otherwise the open thread.
          if (ctx.selectedIds.size > 0) ctx.runBulk('markRead')
          else ctx.markOpenedRead(true)
          break
        case 'markUnread':
          ctx.markOpenedRead(false)
          break
        case 'snooze': {
          const opened = ctx.openedThread
          if (!opened) break
          const preset = snoozePresets(Date.now(), t).find((p) => p.id === 'tomorrow')
          if (!preset) break
          ctx.snooze(opened.thread, preset.at)
          setOpenedThread(null)
          setToast(t('shortcuts.toast.snoozed', { when: preset.label }))
          break
        }
        case 'undo':
          // Gmail's 'z' undoes the last thing you did. An action toast is on
          // screen for 3.5s and is the more recent event, so it wins; otherwise
          // fall through to cancelling a send inside its undo window.
          if (ctx.toastUndo) ctx.runUndo()
          else ctx.undoSend()
          break
        case 'openLabels':
          if (ctx.openedThread) setLabelsSignal((n) => n + 1)
          break
        case 'archiveAndPrev':
        case 'archiveAndNext': {
          const opened = ctx.openedThread
          if (!opened) break
          // Neighbor is resolved BEFORE archiving mutates the list; at a list
          // edge we just archive (archive() already closes the reader).
          const orderedIds = groupThreads(
            ctx.threads,
            ctx.view.kind === 'inbox' ? ctx.settings.inboxType : 'default',
          ).flatMap((g) => g.items.map((t) => t.id))
          const idx = orderedIds.indexOf(opened.thread.id)
          const neighborId =
            idx === -1 ? null : (orderedIds[result.action === 'archiveAndNext' ? idx + 1 : idx - 1] ?? null)
          ctx.archive(opened.thread.id)
          if (neighborId !== null) ctx.openThread(neighborId)
          break
        }
        case 'openCheatSheet':
          setCheatSheetOpen(true)
          break
      }
    }
    document.addEventListener('keydown', handleKeyDown)
    return () => document.removeEventListener('keydown', handleKeyDown)
  }, [])

  // A pending sequence prefix must not survive a scheme switch (spec edge
  // case): the prefix chord may mean something entirely different — or
  // nothing — in the other scheme.
  useEffect(() => {
    pendingRef.current = null
  }, [settings.shortcutScheme])

  // Shell-wide "something is loading" signal for the activity bar under the
  // account switcher: the one indicator that is visible whatever pane you are
  // in. Delayed, so a load that resolves in a few milliseconds never blinks it.
  const activityVisible = useDelayedFlag(
    isBusy({ list: listLoading, reader: readerLoading, refresh: refreshing, remoteSearch: remoteBusy }),
  )
  // The bespoke drafts/snoozed panels get the same spinner-vs-empty treatment
  // ThreadList does for the mail list.
  const listSpinnerReady = useDelayedFlag(listLoading)
  const draftsPlaceholder = loadPlaceholder({
    hasContent: drafts.length > 0,
    loading: listLoading,
    spinnerReady: listSpinnerReady,
  })
  const snoozedPlaceholder = loadPlaceholder({
    hasContent: snoozed.length > 0,
    loading: listLoading,
    spinnerReady: listSpinnerReady,
  })

  // One composer element, placed in one of two slots: inside the conversation
  // (inline reply) or as the floating window.
  const composerEl =
    composer && selectedAccount ? (
      <Composer
        key={composer.nonce}
        accountId={selectedAccount.id}
        fromEmail={defaultAlias(aliases, selectedAccount.email)}
        aliases={aliases}
        inline={composeIsInline}
        seed={composer.seed}
        signatureHtml={signatureHtml}
        onSend={sendMail}
        onClose={() => setComposer(null)}
        onDiscard={(id) => withAccount((acc) => api.discardDraft(acc, id))}
      />
    ) : null
  const inlineComposer = composeIsInline ? composerEl : undefined

  const readerEl =
    selectedAccountId !== null ? (
      <ThreadReader
        inlineComposer={inlineComposer}
        accountId={selectedAccountId}
        thread={openedThread?.thread ?? null}
        messages={openedThread?.messages ?? null}
        labels={labels}
        view={view}
        autoLoadImages={settings.autoLoadImages}
        attachmentsPosition={settings.attachmentsPosition}
        onReply={reply}
        onForward={forward}
        onSetLabels={setThreadLabels}
        onArchive={archive}
        onToggleStar={toggleStar}
        onOverlayChange={setPreviewOverlayOpen}
        labelsSignal={labelsSignal}
        readerWidth={settings.readerWidth}
        loading={readerLoading}
      />
    ) : null

  // Container-level fade-in (Shell Task 9): key on view kind + label + page
  // only — not on search `query` — so retyping a search doesn't replay the
  // fade on every keystroke; it still replays on an actual page/view swap.
  const listKey = `${view.kind}${view.kind === 'label' ? `:${view.labelId}` : ''}:${page}`

  const threadListEl = (
    <ThreadList
      key={listKey}
      threads={threads}
      selectedId={openedThread?.thread.id ?? null}
      accountId={selectedAccountId ?? -1}
      labels={labels}
      density={settings.density}
      paneRight={settings.paneLayout === 'right'}
      inboxType={view.kind === 'inbox' ? settings.inboxType : 'default'}
      removingIds={removingIds}
      selectedIds={selectedIds}
      onSelect={openThread}
      onRefresh={refreshView}
      onArchive={archive}
      onTrash={trash}
      onToggleRead={toggleRead}
      onToggleStar={toggleStar}
      onToggleSelect={selectThread}
      onSelectAll={toggleSelectAll}
      onBulkArchive={() => runBulk('archive')}
      onBulkTrash={() => runBulk('trash')}
      onBulkMarkRead={() => runBulk('markRead')}
      onSnooze={snooze}
      contextActions={{
        reply: (id) => replyToThread(id, false),
        replyAll: (id) => replyToThread(id, true),
        forward: (id) => forwardThread(id),
        move: moveThreadTo,
        setLabels: setLabelsForThread,
        setImportant,
        mute,
        searchFromSender,
      }}
      onThreadDragChange={setDraggingThread}
      syncing={!backfillDone}
      loading={listLoading}
      refreshing={refreshing || remoteBusy}
      pagination={
        isPaginatedView
          ? {
              label: pageLabel(page, total, settings.pageSize, t),
              hasPrev: hasPrevPage,
              hasNext: hasNextPage,
              onPrev: () => goToPage(page - 1),
              onNext: () => goToPage(page + 1),
            }
          : undefined
      }
      headerNote={
        view.kind === 'search'
          ? remoteBusy
            ? t('list.searchingGmail')
            : !backfillDone
              ? t('list.stillIndexing')
              : undefined
          : undefined
      }
    />
  )

  return (
    <div className="flex h-full w-full">
      <Rail pane={pane} sidebarCollapsed={settings.sidebarCollapsed} onSelectPane={selectPane} onToggleSidebar={toggleSidebar} />
      <div className="flex min-w-0 flex-1 flex-col mt-3 bg-[var(--bg)] text-[var(--text-1)]">
      {paneFallback && paneFallback.pane === pane && (
        <PaneFallbackBanner url={paneFallback.url} message={paneFallback.message} onDismiss={() => setPaneFallback(null)} />
      )}
      <ReconnectBar
        accounts={brokenAccounts}
        onReconnect={(id) => void reconnectAccountWithToast(id)}
        onReview={() => setReconnectDialogOpen(true)}
      />
      <AccountSwitcher
        accounts={accounts}
        selectedId={selectedAccountId}
        unreadCounts={unreadCounts}
        busy={busy}
        onSelect={setSelectedAccountId}
        onAdd={addAccount}
        onReconnect={(id) => void reconnectAccountWithToast(id)}
        onToggleMute={(a) => void api.setMuted(a.id, !a.notificationsMuted)}
        onDropThread={copyThread}
        onDropLabel={copyLabelToAccount}
        onOpenSettings={() => setQuickSettingsOpen(true)}
      >
        <SearchBar
          ref={searchInputRef}
          onSuggest={suggestSearch}
          onSubmit={searchSubmit}
          onOpenThread={openThread}
          onClear={clearSearch}
        />
      </AccountSwitcher>
      <ActivityBar active={activityVisible} />
      {draggingThread && accounts.length > 1 && (
        <DropBar accounts={accounts} activeAccountId={selectedAccountId} onDropThread={copyThread} onDropLabel={copyLabelToAccount} />
      )}
      <div className={`flex min-h-0 flex-1 px-2 pb-2 ${settings.sidebarCollapsed ? 'gap-0' : 'gap-2'}`}>
        <div
          className={`sidebar-collapse shrink-0 overflow-hidden ${settings.sidebarCollapsed ? 'w-0 pointer-events-none' : ''}`}
          style={settings.sidebarCollapsed ? undefined : { width: sidebarWidthPx(settings.sidebarWidth) }}
          {...(settings.sidebarCollapsed ? { inert: true } : {})}
        >
          <div className={`sidebar-fade h-full ${settings.sidebarCollapsed ? 'opacity-0' : 'opacity-100'}`}>
            <Sidebar
              labels={labels}
              view={view}
              counts={viewCounts}
              onSelect={selectView}
              onCompose={() => openComposer(newComposeSeed())}
              onManageLabels={() => setManagingLabels(true)}
              onDropThread={dropOnLabel}
              accountId={selectedAccountId}
              onLabelDragChange={setDraggingThread}
              labelMenu={{
                accounts,
                currentAccountId: selectedAccountId ?? -1,
                actionsFor: labelMenuActionsFor,
              }}
              hiddenSystemViews={settings.hiddenSystemViews}
              sidebarDensity={settings.sidebarDensity}
            />
          </div>
        </div>
        <div className="flex min-h-0 flex-1 overflow-hidden rounded-2xl bg-[var(--surface)] shadow-sm">
          {view.kind === 'settings' ? (
            <SettingsView
              settings={settings}
              onChange={changeSettings}
              onBack={() => selectView({ kind: 'inbox' })}
              accounts={accounts}
              selectedAccountId={selectedAccountId}
              onSetMuted={(accountId, muted) => void api.setMuted(accountId, muted)}
              onReconnect={addAccount}
              labels={labels}
              onSetAccountColor={(accountId, color) => void api.setAccountColor(accountId, color)}
              onSetAccountBadgeEnabled={(accountId, enabled) => void api.setAccountBadgeEnabled(accountId, enabled)}
              onSetNotifySound={(accountId, sound) => void api.setNotifySound(accountId, sound)}
              onRemoveAccount={(a) => void api.removeAccount(a.id)}
              onReorderAccounts={(orderedIds) => void api.reorderAccounts(orderedIds)}
              defaultMailApp={defaultMailApp}
              onSetDefaultMailApp={setAsDefaultMailApp}
              onCustomizeShortcuts={() => setShortcutEditorOpen(true)}
              onCreateLabel={createLabel}
              onRenameLabel={renameLabel}
              onSetLabelColor={setLabelColor}
              onDeleteLabel={deleteLabel}
            />
          ) : view.kind === 'drafts' ? (
            <>
              <div className="w-80 shrink-0 overflow-y-auto border-r border-[var(--hairline)]">
                {draftsPlaceholder === 'spinner' && <LoadingBlock label={t('loading.drafts')} padding="40px 20px" />}
                {draftsPlaceholder === 'empty' && <div className="p-3 text-sm text-[var(--text-2)]">{t('drafts.empty')}</div>}
                {drafts.map((d) => (
                  <div
                    key={d.draftId}
                    onClick={() => openComposer({ ...payloadToSeed(d.payload), draftId: d.draftId })}
                    className="group relative cursor-pointer border-b border-[var(--hairline)] py-2.5 pl-3 pr-10 hover:bg-[var(--surface-raised)]"
                  >
                    <div className="truncate font-bold">{d.payload.subject || t('common.noSubject')}</div>
                    <div className="truncate text-xs text-[var(--text-2)]">{d.payload.to.join(', ')}</div>
                    <div className="text-[11px] text-[var(--text-3)]">{new Date(d.updatedAt).toLocaleString()}</div>
                    <button
                      type="button"
                      // The row itself opens the draft; deleting must not also
                      // open the thing being deleted.
                      onClick={(e) => {
                        e.stopPropagation()
                        deleteDraft(d.draftId, d.payload.subject)
                      }}
                      title={t('drafts.delete')}
                      aria-label={t('drafts.delete')}
                      className="absolute right-2 top-2 rounded-full p-1.5 text-[var(--text-2)] opacity-0 hover:bg-[var(--hover)] hover:text-[var(--text-1)] focus-visible:opacity-100 group-hover:opacity-100"
                    >
                      <Trash size={16} />
                    </button>
                  </div>
                ))}
              </div>
              {readerEl}
            </>
          ) : view.kind === 'snoozed' ? (
            <>
              <div className="w-96 shrink-0 overflow-y-auto border-r border-[var(--hairline)]">
                <div className="p-2">
                  <button
                    onClick={() => selectedAccountId !== null && reloadSnoozed(selectedAccountId)}
                    className="flex items-center gap-1.5 rounded-full px-2 py-1 text-sm hover:bg-[var(--hover)]"
                    aria-busy={listLoading || undefined}
                  >
                    {listLoading ? <Spinner size={16} /> : <Refresh size={16} />} {t('snoozed.refresh')}
                  </button>
                </div>
                {snoozedPlaceholder === 'spinner' && <LoadingBlock label={t('loading.snoozed')} padding="40px 20px" />}
                {snoozedPlaceholder === 'empty' && <p className="px-2 py-2 text-sm text-[var(--text-2)]">{t('snoozed.empty')}</p>}
                {snoozed.map((s) => (
                  <div key={s.id} className="border-b border-[var(--hairline)] px-2 py-2">
                    <div className="overflow-hidden text-ellipsis whitespace-nowrap">{s.subject}</div>
                    <div className="overflow-hidden text-ellipsis whitespace-nowrap text-[13px] text-[var(--text-2)]">
                      {s.snippet}
                    </div>
                    <div className="mt-0.5 text-xs text-[var(--text-2)]">
                      {t('snoozed.until', { date: new Date(s.wakeAt).toLocaleString() })}
                    </div>
                    <div className="mt-1">
                      <button
                        onClick={() => unsnooze(s.id)}
                        className="rounded-full px-2 py-1 text-sm hover:bg-[var(--hover)]"
                      >
                        {t('snoozed.unsnooze')}
                      </button>
                    </div>
                  </div>
                ))}
              </div>
              {readerEl}
            </>
          ) : settings.paneLayout === 'right' ? (
            <div
              className="grid min-h-0 flex-1"
              style={{ gridTemplateColumns: listColumnsTemplate(settings.listWidth), gridTemplateRows: 'minmax(0, 1fr)' }}
            >
              {threadListEl}
              {readerEl}
            </div>
          ) : settings.paneLayout === 'bottom' ? (
            <div
              className="grid min-h-0 flex-1"
              style={{ gridTemplateColumns: 'minmax(0, 1fr)', gridTemplateRows: 'minmax(140px, 42%) minmax(0, 1fr)' }}
            >
              <div className="min-h-0 overflow-hidden border-b border-[var(--hairline)]">{threadListEl}</div>
              {readerEl}
            </div>
          ) : openedThread ? (
            <div className="flex min-h-0 flex-1 flex-col">
              <div className="flex-none border-b border-[var(--hairline)] px-3 py-1.5">
                <button
                  onClick={() => setOpenedThread(null)}
                  className="flex items-center gap-1.5 rounded-full px-3 py-1 text-sm hover:bg-[var(--hover)]"
                  style={{ color: 'var(--accent)' }}
                >
                  <ArrowLeft size={16} /> {t('reader.back')}
                </button>
              </div>
              {readerEl}
            </div>
          ) : (
threadListEl
          )}
        </div>
      </div>
      {(outbox.some((o) => o.state === 'failed' || o.state === 'pending' || o.state === 'sending') ||
        transfers.length > 0 ||
        toast) && (
        <div className="fixed bottom-6 left-6 z-[70] flex flex-col gap-2">
          {outbox.map((o) =>
            o.state === 'pending' && o.nextAttemptAt > nowTick ? (
              <div
                key={o.id}
                className="toast-in rounded-lg bg-[#323639] px-5 py-3.5 text-sm text-[#e8eaed] shadow-[0_4px_12px_rgba(0,0,0,.3)]"
              >
                <Clock size={14} className="mr-1 inline-block align-text-bottom" />{' '}
                {t('outbox.sendingIn', {
                  subject: o.payload.subject,
                  seconds: Math.max(0, Math.ceil((o.nextAttemptAt - nowTick) / 1000)),
                })}{' '}
                <button
                  onClick={() =>
                    withAccount(async (accountId) => {
                      const payload = await api.cancelOutbox(accountId, o.id)
                      if (payload) openComposer(payloadToSeed(payload))
                    })
                  }
                  className="text-[#a8c7fa] hover:underline"
                >
                  {t('outbox.undo')}
                </button>
              </div>
            ) : (
              <div
                key={o.id}
                className="toast-in rounded-lg bg-[#323639] px-5 py-3.5 text-sm text-[#e8eaed] shadow-[0_4px_12px_rgba(0,0,0,.3)]"
              >
                {o.state === 'failed' ? (
                  <Warning size={14} className="mr-1 inline-block align-text-bottom" />
                ) : (
                  <Clock size={14} className="mr-1 inline-block align-text-bottom" />
                )}{' '}
                {t('outbox.stateLine', {
                  subject: o.payload.subject,
                  state:
                    o.state === 'pending'
                      ? t('outbox.statePending')
                      : o.state === 'sending'
                        ? t('outbox.stateSending')
                        : t('outbox.stateFailed'),
                })}
                {o.lastError && ` (${o.lastError})`}{' '}
                {o.state === 'failed' && selectedAccountId !== null && (
                  <>
                    <button
                      onClick={() => void api.retryOutbox(selectedAccountId, o.id)}
                      className="text-[#a8c7fa] hover:underline"
                    >
                      {t('outbox.retry')}
                    </button>{' '}
                    <button
                      onClick={() => void api.discardOutbox(selectedAccountId, o.id)}
                      className="text-[#a8c7fa] hover:underline"
                    >
                      {t('outbox.discard')}
                    </button>
                  </>
                )}
              </div>
            ),
          )}
          {transfers.map((tr) => {
            // A pending transfer is held (not retrying) while its source or
            // target account needs reconnect — claimNextTransfer skips it. Derive
            // that from the already-loaded accounts so the strip can say so.
            const held =
              tr.state !== 'failed' &&
              (accounts.find((a) => a.id === tr.sourceAccountId)?.connectionState === 'reconnect_needed' ||
                accounts.find((a) => a.id === tr.targetAccountId)?.connectionState === 'reconnect_needed')
            return (
              <div
                key={`tr-${tr.id}`}
                className="toast-in rounded-lg bg-[#323639] px-5 py-3.5 text-sm text-[#e8eaed] shadow-[0_4px_12px_rgba(0,0,0,.3)]"
              >
                {tr.state === 'failed' ? (
                  <Warning size={14} className="mr-1 inline-block align-text-bottom" />
                ) : (
                  <Clock size={14} className="mr-1 inline-block align-text-bottom" />
                )}{' '}
                {held && t('transfer.waitingReconnect')}
                {t('transfer.copyLine', {
                  subject: tr.threadSubject,
                  email: accounts.find((a) => a.id === tr.targetAccountId)?.email ?? '',
                })}
                {tr.lastError && ` (${tr.lastError})`}{' '}
                {tr.state === 'failed' && (
                  <>
                    <button onClick={() => void api.retryTransfer(tr.id)} className="text-[#a8c7fa] hover:underline">
                      {t('outbox.retry')}
                    </button>{' '}
                    <button onClick={() => void api.discardTransfer(tr.id)} className="text-[#a8c7fa] hover:underline">
                      {t('outbox.discard')}
                    </button>
                  </>
                )}
              </div>
            )
          })}
          {toast && (
            <div className="toast-in flex items-center gap-4 rounded-lg bg-[#323639] px-5 py-3.5 text-sm text-[#e8eaed] shadow-[0_4px_12px_rgba(0,0,0,.3)]">
              <span>{toast}</span>
              {toastUndo && (
                <button
                  type="button"
                  onClick={runUndo}
                  className="flex-none font-medium text-[#8ab4f8] hover:underline"
                >
                  {t('toast.undo')}
                </button>
              )}
            </div>
          )}
        </div>
      )}
      {!composeIsInline && composerEl}
      <QuickSettings
        open={quickSettingsOpen}
        onClose={() => setQuickSettingsOpen(false)}
        settings={settings}
        onChange={changeSettings}
        onOpenFullSettings={() => {
          setQuickSettingsOpen(false)
          setView({ kind: 'settings' })
        }}
      />
      {managingLabels && (
        <LabelManager
          labels={labels}
          onCreate={createLabel}
          onRename={renameLabel}
          onSetColor={setLabelColor}
          onDelete={deleteLabel}
          onClose={() => setManagingLabels(false)}
        />
      )}
      {cheatSheetOpen && (
        <ShortcutCheatSheet
          scheme={settings.shortcutScheme}
          platform={SHORTCUT_PLATFORM}
          overrides={settings.shortcutOverrides[settings.shortcutScheme]}
          onClose={() => setCheatSheetOpen(false)}
        />
      )}
      {shortcutEditorOpen && (
        <ShortcutSettingsModal
          scheme={settings.shortcutScheme}
          platform={SHORTCUT_PLATFORM}
          overrides={settings.shortcutOverrides}
          onChange={(next) => changeSettings({ shortcutOverrides: next })}
          onClose={() => setShortcutEditorOpen(false)}
        />
      )}
      {reconnectDialogOpen && brokenAccounts.length > 0 && (
        <ReconnectDialog accounts={brokenAccounts} onReconnect={reconnectAccount} onClose={dismissReconnectDialog} />
      )}
      {moveToOpen && openedThread && (
        <MoveToMenu
          thread={openedThread.thread}
          labels={labels}
          onMove={(target) => moveOpenThreadTo(openedThread.thread.id, target)}
          onClose={() => setMoveToOpen(false)}
        />
      )}
    </div>
    </div>
  )
}

// Slim strip shown over the pane area when Google blocks embedded sign-in for
// Chat/Meet. "Open in browser" hands the URL to the main process, which only
// opens validated https google.com URLs (shell:openExternal / isAllowedPaneUrl).
function PaneFallbackBanner({ url, message, onDismiss }: { url: string; message: string; onDismiss: () => void }) {
  const t = useT()
  return (
    <div
      className="pane-in fixed top-0 z-50 flex items-center gap-3 px-4 py-2 text-[13px]"
      style={{
        left: RAIL_WIDTH,
        right: 0,
        background: 'var(--surface-raised)',
        color: 'var(--text-2)',
        borderBottom: '1px solid var(--hairline)',
      }}
    >
      <span className="flex-1">{message}</span>
      <button
        type="button"
        className="rounded px-2 py-1 font-medium"
        style={{ color: 'var(--accent)' }}
        onClick={() => void api.openExternal(url)}
      >
        {t('pane.openInBrowser')}
      </button>
      <button
        type="button"
        className="flex items-center px-1 opacity-60 hover:opacity-100"
        onClick={onDismiss}
        aria-label={t('common.dismiss')}
      >
        <Close size={14} />
      </button>
    </div>
  )
}
