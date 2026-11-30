/**
 * Compose "insert from Drive" picker: a modal with Recent / My Drive / Shared
 * drives / Shared with me tabs and a card grid, laid out like Google's own
 * picker. Cards show
 * the file-type icon rather than a content thumbnail — thumbnails are derived
 * from file content, which the app's drive.metadata.readonly scope explicitly
 * forbids. Controlled: owns its own browse state but no composer state, and
 * never touches the editable body; picking a file calls onInsert. Read-only —
 * this never downloads, uploads, or reshares anything.
 */

import { useEffect, useRef, useState } from 'react'
import type { DriveFile } from '../../../../shared/types'
import { isScopeError } from '../../../../shared/scope'
import { api } from '../../api'
import { useT } from '../../i18n'
import { ComposeModal } from './ComposeModal'
import { Drive } from '../icons'
import { LoadingBlock } from '../Spinner'
import { driveIconUrl, groupByModified, isFolder, type DriveGroupKey } from './driveGroups'

export interface DrivePickerProps {
  open: boolean
  accountId: number
  onInsert: (file: DriveFile) => void
  onClose: () => void
}

type Tab = 'recent' | 'myDrive' | 'sharedDrives' | 'shared'

interface Crumb {
  id: string
  name: string
  /** Set when the crumb is inside a shared drive; absent for My Drive. */
  driveId?: string
}

const SEARCH_DEBOUNCE_MS = 250
const TAB_BTN = 'border-b-2 px-3 pb-2 text-sm font-medium'
const GROUP_LABEL: Record<DriveGroupKey, string> = {
  today: 'drive.groupToday',
  yesterday: 'drive.groupYesterday',
  thisMonth: 'drive.groupThisMonth',
  earlier: 'drive.groupEarlier',
}

export function DrivePicker(props: DrivePickerProps) {
  const t = useT()
  const [tab, setTab] = useState<Tab>('recent')
  const [crumbs, setCrumbs] = useState<Crumb[]>([])
  const [query, setQuery] = useState('')
  const [files, setFiles] = useState<DriveFile[]>([])
  const [loading, setLoading] = useState(false)
  const [scopeError, setScopeError] = useState(false)
  // Distinct from scopeError: anything the IPC handler rethrows rather than
  // converting to a typed ScopeError — offline, a 500, an AuthNeededError, or
  // the 403 accessNotConfigured Google returns when the scopes were granted
  // but the Drive API was never enabled on the Cloud project.
  const [loadFailed, setLoadFailed] = useState(false)
  const debounceRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  // Latest-wins guard: only the newest in-flight request may apply results.
  // Bumped on close so a slow request resolving after dismissal cannot set
  // state on a closed picker.
  const seqRef = useRef(0)
  const wasOpenRef = useRef(false)
  const lastQueryRef = useRef('')

  useEffect(() => {
    if (!props.open) {
      wasOpenRef.current = false
      seqRef.current++
      clearTimeout(debounceRef.current)
      return
    }
    const justOpened = !wasOpenRef.current
    wasOpenRef.current = true
    // Reopening starts at Recent. Return after resetting instead of falling
    // through: the state below is the state we are about to discard, so
    // running now would fetch the folder we were last in and bin the result.
    // The setters re-enter this effect with the cleared state.
    if (justOpened && (query !== '' || tab !== 'recent' || crumbs.length > 0)) {
      setQuery('')
      setTab('recent')
      setCrumbs([])
      setLoading(true)
      return
    }

    clearTimeout(debounceRef.current)
    const seq = ++seqRef.current
    setLoading(true)
    setLoadFailed(false)

    const apply = (res: DriveFile[] | { scopeError: true }): void => {
      if (seq !== seqRef.current) return
      setLoading(false)
      if (isScopeError(res)) {
        setScopeError(true)
        setFiles([])
      } else {
        setScopeError(false)
        setFiles(res)
      }
    }

    const fail = (e: unknown): void => {
      if (seq !== seqRef.current) return
      console.warn('[drive-picker] load failed:', e)
      setLoading(false)
      setLoadFailed(true)
      setScopeError(false)
      setFiles([])
    }

    const run = (): void => {
      const trimmed = query.trim()
      const crumb = crumbs.length > 0 ? crumbs[crumbs.length - 1] : null
      // Once inside a folder the breadcrumb decides what to list, whatever tab
      // we arrived from. Recent and "shared with me" contain folders too, and
      // consulting the crumb only on the browse tabs meant clicking one of
      // those re-ran the tab's own query — redrawing the list you came from,
      // which reads as being thrown back a page.
      // At the root, search wins: a search box in a file picker spans every
      // drive the user can reach, not just the open tab.
      const req = crumb
        ? crumb.driveId
          ? api.driveListInDrive(props.accountId, crumb.driveId, crumb.id)
          : api.driveListFolder(props.accountId, crumb.id)
        : trimmed
          ? api.driveSearch(props.accountId, trimmed)
          : tab === 'myDrive'
            ? api.driveListFolder(props.accountId, 'root')
            : tab === 'sharedDrives'
              ? api.driveListSharedDriveFolders(props.accountId)
              : tab === 'shared'
                ? api.driveListSharedWithMe(props.accountId)
                : api.driveListRecent(props.accountId)
      void req.then(apply).catch(fail)
    }

    // Only typing is debounced. Opening a folder or switching tabs is a direct
    // action and waiting 250ms before even starting the request is felt.
    const typing = query.trim().length > 0 && query !== lastQueryRef.current
    lastQueryRef.current = query
    if (justOpened || !typing) run()
    else debounceRef.current = setTimeout(run, SEARCH_DEBOUNCE_MS)
    return () => clearTimeout(debounceRef.current)
  }, [props.open, props.accountId, tab, query, crumbs])

  const openTab = (next: Tab): void => {
    setTab(next)
    setCrumbs([])
    setQuery('')
  }

  const searching = query.trim().length > 0
  const inFolder = crumbs.length > 0
  // Recent and search results are time-ordered, so date headings help. A
  // folder listing is name-ordered — grouping it by date would scatter it.
  const browsing = inFolder || ((tab === 'myDrive' || tab === 'sharedDrives') && !searching)
  const grouped = browsing ? null : groupByModified(files, Date.now())

  // Entering a folder drops the search, otherwise the search query would keep
  // overriding the folder we just navigated into.
  const openFolder = (file: DriveFile): void => {
    setQuery('')
    setCrumbs((c) => [...c, { id: file.id, name: file.name, driveId: file.driveId }])
  }

  const card = (file: DriveFile): React.JSX.Element => {
    const folder = isFolder(file)
    const icon = driveIconUrl(file.iconLink, 64)
    return (
      <button
        key={file.id}
        type="button"
        onClick={() => (folder ? openFolder(file) : props.onInsert(file))}
        title={file.name}
        className="flex flex-col overflow-hidden rounded-lg border border-[var(--hairline-strong)] text-left hover:border-[var(--accent)] hover:bg-[var(--hover)]"
      >
        <span className="flex h-[104px] items-center justify-center bg-[var(--hover)]/50">
          {icon ? (
            <img src={icon} alt="" referrerPolicy="no-referrer" width={40} height={40} />
          ) : (
            <span className="text-2xl text-[var(--text-3)]">□</span>
          )}
        </span>
        <span className="flex items-center gap-2 border-t border-[var(--hairline)] px-2 py-2">
          {icon && <img src={icon} alt="" referrerPolicy="no-referrer" width={16} height={16} className="flex-none" />}
          <span className="truncate text-xs text-[var(--text-1)]">{file.name}</span>
        </span>
      </button>
    )
  }

  const grid = (items: DriveFile[]): React.JSX.Element => (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-3">{items.map(card)}</div>
  )

  return (
    <ComposeModal open={props.open} title={t('drive.title')} onClose={props.onClose}>
      <input
        type="text"
        value={query}
        autoFocus
        onChange={(e) => setQuery(e.target.value)}
        placeholder={t('drive.searchPlaceholder')}
        aria-label={t('drive.searchPlaceholder')}
        className="mb-3 w-full rounded-full border border-[var(--hairline-strong)] bg-[var(--hover)]/40 px-4 py-2 text-sm text-[var(--text-1)] outline-none focus:border-[var(--accent)]"
      />

      <div className="mb-3 flex gap-1 border-b border-[var(--hairline)]">
        {(['recent', 'myDrive', 'sharedDrives', 'shared'] as Tab[]).map((id) => (
          <button
            key={id}
            type="button"
            onClick={() => openTab(id)}
            className={`${TAB_BTN} ${
              tab === id
                ? 'border-[var(--accent)] text-[var(--accent)]'
                : 'border-transparent text-[var(--text-2)] hover:text-[var(--text-1)]'
            }`}
          >
            {t(`drive.tab.${id}`)}
          </button>
        ))}
      </div>

      {/* Shown whenever we are inside a folder, on every tab and even when the
          folder turns out to be empty — the trail is how you know where you
          are and how you get back out. */}
      {inFolder && (
        <div className="mb-2 flex flex-wrap items-center gap-1 text-xs text-[var(--text-2)]">
          <button
            type="button"
            onClick={() => setCrumbs([])}
            className="rounded px-1 py-0.5 hover:bg-[var(--hover)]"
          >
            {t(`drive.tab.${tab}`)}
          </button>
          {crumbs.map((crumb, i) => (
            <span key={crumb.id} className="flex items-center gap-1">
              <span aria-hidden="true">›</span>
              <button
                type="button"
                onClick={() => setCrumbs((c) => c.slice(0, i + 1))}
                className="max-w-[160px] truncate rounded px-1 py-0.5 hover:bg-[var(--hover)]"
              >
                {crumb.name}
              </button>
            </span>
          ))}
        </div>
      )}

      {scopeError ? (
        <p className="px-1 py-8 text-center text-sm text-[var(--text-2)]">{t('drive.reconnectNeeded')}</p>
      ) : loadFailed ? (
        <p className="px-1 py-8 text-center text-sm text-[var(--danger)]">{t('drive.loadFailed')}</p>
      ) : loading ? (
        <LoadingBlock label={t('drive.loading')} padding="32px 4px" />
      ) : files.length === 0 ? (
        <p className="px-1 py-8 text-center text-sm text-[var(--text-2)]">
          {inFolder
            ? t('drive.emptyFolder')
            : tab === 'sharedDrives' && !searching
              ? t('drive.noDrives')
              : t('drive.noResults')}
        </p>
      ) : grouped ? (
        <div className="flex flex-col gap-4">
          {grouped.map((group) => (
            <div key={group.key}>
              <p className="mb-2 text-xs font-medium text-[var(--text-2)]">{t(GROUP_LABEL[group.key])}</p>
              {grid(group.files)}
            </div>
          ))}
        </div>
      ) : (
        grid(files)
      )}
    </ComposeModal>
  )
}
