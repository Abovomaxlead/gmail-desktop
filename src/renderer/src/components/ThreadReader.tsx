/**
 * Right-pane thread reader: renders every message in the open thread, each
 * body in a sandboxed, CSP-locked iframe (blocking scripts and remote images
 * unless the sender is allowed or auto-load is on), with per-message sender
 * details, star/reply/reply-all/forward/label controls, and an attachments
 * list that opens `AttachmentPreview` (above or below the body, per the
 * `attachmentsPosition` setting). Shows a spinner while a thread is being
 * opened, and `EmptyReader` when no thread is open.
 */

import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import type { AttachmentMeta, LabelRow, MessageRow, ThreadRow } from '../../../shared/types'
import { type AttachmentsPosition, type ReaderWidth, attachmentsAbove, readerMaxWidth } from '../../../shared/settings'
import { displayName, emailOf } from '../../../shared/address'
import { stripActiveMarkup } from '../../../shared/html'
import { splitQuotedHtml, splitQuotedText } from '../../../shared/quotedText'
import type { View } from '../App'
import { api } from '../api'
import { attachmentLabel } from '../lib/attachmentLabel'
import { folderChipFor } from '../lib/folderChip'
import { hashColor } from '../lib/hashColor'
import { loadPlaceholder } from '../lib/loadingState'
import { useDelayedFlag } from '../lib/usePending'
import { useT } from '../i18n'
import { AttachmentPreview } from './AttachmentPreview'
import { downloadAttachment } from '../lib/download'
import { formatSize } from '../lib/formatSize'
import { Close, Star, StarFilled } from './icons'
import { LoadingBlock, Spinner } from './Spinner'

function escapeHtml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
}

function MessageBody({ html, text, imagesAllowed }: { html: string | null; text: string | null; imagesAllowed: boolean }) {
  // Remote images are blocked by CSP unless the sender is allowed. Scripts
  // are always blocked by the sandbox attribute (no allow-scripts).
  const imgSrc = imagesAllowed ? "img-src * data:" : "img-src data:"
  const frameRef = useRef<HTMLIFrameElement>(null)
  const [height, setHeight] = useState(420)
  const t = useT()
  // Quoted history is collapsed by default (Gmail's "···"). The body iframe runs
  // no script, so the toggle lives out here in React and the frame is rebuilt
  // with or without the quote rather than hiding it in the document.
  const [showQuoted, setShowQuoted] = useState(false)
  const split = html !== null ? splitQuotedHtml(html) : splitQuotedText(text ?? '')
  const hasQuote = split.quoted !== ''
  const bodyMarkup =
    html !== null
      ? stripActiveMarkup(showQuoted || !hasQuote ? html : split.visible)
      : `<pre style="white-space: pre-wrap">${escapeHtml(showQuoted || !hasQuote ? (text ?? '') : split.visible)}</pre>`
  const doc = [
    '<!doctype html><html><head>',
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; ${imgSrc}; style-src 'unsafe-inline'">`,
    '<base target="_blank">',
    '<style>body{margin:0;font-family:system-ui;font-size:14px;line-height:1.7;color:#202124}p{margin:0 0 16px}</style>',
    '</head><body>',
    // Strip <meta>/<base> from message HTML so it can't refresh-navigate or
    // re-target this iframe. Residual risk: an explicit target="_self" link
    // can still navigate the frame on click — accepted for v1.
    bodyMarkup,
    '</body></html>',
  ].join('')
  // Size the frame to its content so the reader's outer scrollbar is the
  // only one — the message reads full-length instead of panning a fixed box.
  // The measurement needs allow-same-origin; that stays safe because the
  // content can never run script (no allow-scripts on the sandbox AND the
  // CSP's default-src 'none'), so nothing inside can reach the parent.
  useEffect(() => {
    const frame = frameRef.current
    if (!frame) return
    let observer: ResizeObserver | null = null
    const measure = () => {
      const el = frame.contentDocument?.documentElement
      if (el) setHeight(el.scrollHeight)
    }
    const onLoad = () => {
      measure()
      const body = frame.contentDocument?.body
      if (body) {
        // Images stream in after load and reflow the message — track it.
        observer?.disconnect()
        observer = new ResizeObserver(measure)
        observer.observe(body)
      }
    }
    frame.addEventListener('load', onLoad)
    onLoad() // srcDoc may already be parsed by the time the effect runs
    return () => {
      frame.removeEventListener('load', onLoad)
      observer?.disconnect()
    }
  }, [doc])

  return (
    <>
      <iframe
        ref={frameRef}
        sandbox="allow-same-origin allow-popups allow-popups-to-escape-sandbox"
        srcDoc={doc}
        className="w-full border-0 bg-white"
        style={{ height }}
      />
      {hasQuote && (
        <button
          type="button"
          onClick={() => setShowQuoted((v) => !v)}
          title={showQuoted ? t('reader.hideQuoted') : t('reader.showQuoted')}
          aria-label={showQuoted ? t('reader.hideQuoted') : t('reader.showQuoted')}
          aria-expanded={showQuoted}
          className="mt-1 flex h-[18px] items-center rounded bg-[var(--hover)] px-2 text-[11px] leading-none text-[var(--text-2)] hover:bg-[var(--hairline-strong)]"
        >
          •••
        </button>
      )}
    </>
  )
}

// A message's attachment chips: click a chip to preview, the hover badge to
// download. Rendered either above or below the body (see `attachmentsPosition`),
// so the caller supplies the spacing that separates it from the body.
function AttachmentList({
  accountId,
  messageId,
  attachments,
  onPreview,
  className,
}: {
  accountId: number
  messageId: string
  attachments: AttachmentMeta[]
  onPreview: (a: AttachmentMeta) => void
  className?: string
}) {
  const t = useT()
  if (attachments.length === 0) return null
  return (
    <div className={className}>
      <div className="mb-2.5 text-[13px] text-[var(--text-2)]">{attachmentLabel(attachments.length, t)}</div>
      <div className="flex flex-wrap gap-3">
        {attachments.map((a) => (
          <div key={a.attachmentId} className="group relative">
            <button
              type="button"
              onClick={() => onPreview(a)}
              title={t('reader.preview', { filename: a.filename })}
              className="flex min-w-[200px] items-center gap-3 rounded-xl border border-[var(--hairline-strong)] bg-[var(--surface)] py-3 pr-12 pl-3.5 text-left hover:shadow-sm"
            >
              <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-[#e8f0fe] text-[#0b57d0]">
                <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
                  <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
                  <polyline points="14 2 14 8 20 8" />
                </svg>
              </span>
              <span className="min-w-0">
                <div className="truncate text-[13px] text-[var(--text-1)]">{a.filename}</div>
                <div className="text-[11px] text-[var(--text-3)]">{formatSize(a.sizeBytes, t)}</div>
              </span>
            </button>
            <button
              type="button"
              onClick={() => void downloadAttachment(accountId, messageId, a)}
              title={t('reader.download', { filename: a.filename })}
              aria-label={t('reader.download', { filename: a.filename })}
              className="absolute top-1/2 right-2.5 flex size-8 -translate-y-1/2 items-center justify-center rounded-full bg-[var(--surface)] text-[var(--text-2)] opacity-0 group-hover:opacity-100 hover:bg-[var(--hover)] focus-visible:opacity-100"
            >
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
                <polyline points="7 10 12 15 17 10" />
                <line x1="12" y1="15" x2="12" y2="3" />
              </svg>
            </button>
          </div>
        ))}
      </div>
    </div>
  )
}

function LabelsMenu({
  thread,
  labels,
  onSetLabels,
  openSignal,
}: {
  thread: ThreadRow
  labels: LabelRow[]
  onSetLabels: (add: string[], remove: string[]) => void
  openSignal?: number
}) {
  const t = useT()
  const [open, setOpen] = useState(false)
  const menuRef = useRef<HTMLDivElement>(null)
  const users = labels.filter((l) => l.type === 'user')

  useEffect(() => {
    if (!open) return
    const onOutsideClick = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) setOpen(false)
    }
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      // Capture phase + stopPropagation: while this menu is open, it owns
      // Escape exclusively so App's bubble-phase shortcut router never sees
      // the keystroke and can't also close the open thread on the same press.
      e.stopPropagation()
      setOpen(false)
    }
    // 'click' (not 'mousedown') so the menu survives interactions like a
    // drag gesture that starts inside it, closing only on a real outside click.
    document.addEventListener('click', onOutsideClick)
    document.addEventListener('keydown', onKeyDown, { capture: true })
    return () => {
      document.removeEventListener('click', onOutsideClick)
      document.removeEventListener('keydown', onKeyDown, { capture: true })
    }
  }, [open])

  // The `l` shortcut: App bumps a counter; a CHANGE (not the mount value)
  // opens the menu. Comparing against the mount-time value keeps a remembered
  // nonzero signal from auto-opening the menu when the reader remounts on a
  // different thread.
  const lastSignal = useRef(openSignal)
  useEffect(() => {
    if (openSignal !== undefined && openSignal !== lastSignal.current) {
      lastSignal.current = openSignal
      setOpen(true)
    }
  }, [openSignal])

  return (
    <div className="relative" ref={menuRef}>
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        title={t('reader.labels')}
        className="flex size-9 items-center justify-center rounded-full text-[var(--text-2)] hover:bg-[var(--hover)]"
      >
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
          <path d="M20.59 13.41 13.41 20.59a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82Z" />
          <circle cx="7" cy="7" r="1" fill="currentColor" stroke="none" />
        </svg>
      </button>
      {open && (
        <div className="menu-in absolute top-full right-0 z-20 mt-2 min-w-[180px] overflow-hidden rounded-xl border border-[var(--hairline-strong)] bg-[var(--surface)] p-2 shadow-lg">
          {users.length === 0 && <div className="px-2 py-1 text-[13px] text-[var(--text-2)]">{t('reader.noLabels')}</div>}
          {users.map((l) => (
            <label
              key={l.id}
              className="flex cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-[13px] whitespace-nowrap text-[var(--text-1)] hover:bg-[var(--surface-raised)]"
            >
              <input
                type="checkbox"
                checked={thread.labelIds.includes(l.id)}
                onChange={(e) => onSetLabels(e.target.checked ? [l.id] : [], e.target.checked ? [] : [l.id])}
              />
              {l.name}
            </label>
          ))}
        </div>
      )}
    </div>
  )
}

function MessageView({
  accountId,
  msg,
  thread,
  labels,
  starred,
  autoLoadImages,
  attachmentsPosition,
  onReply,
  onForward,
  onToggleStar,
  onSetLabels,
  onPreviewChange,
  labelsSignal,
}: {
  accountId: number
  msg: MessageRow
  thread: ThreadRow
  labels: LabelRow[]
  starred: boolean
  // When true (global "Automatically load external images" setting), remote
  // images load in every message without consulting the per-sender allowlist.
  autoLoadImages: boolean
  // Chips above the body ('top') or after it ('bottom').
  attachmentsPosition: AttachmentsPosition
  onReply?: (msg: MessageRow, all: boolean) => void
  onForward?: (msg: MessageRow) => void
  onToggleStar?: () => void
  onSetLabels: (add: string[], remove: string[]) => void
  // Reports this message's attachment-preview overlay open/closed state, keyed
  // by message id, so ThreadReader can aggregate across all messages in the
  // thread. Fired on open, on close, and (via the cleanup below) on unmount —
  // e.g. when the thread changes out from under an open preview — so the
  // parent never gets stuck thinking an overlay is still open.
  onPreviewChange?: (messageId: string, open: boolean) => void
  labelsSignal?: number
}) {
  const t = useT()
  const [imagesAllowed, setImagesAllowed] = useState(false)
  const [detailsOpen, setDetailsOpen] = useState(false)
  const [preview, setPreview] = useState<AttachmentMeta | null>(null)
  const sender = emailOf(msg.from)
  const name = displayName(msg.from)
  const above = attachmentsAbove(attachmentsPosition)

  useEffect(() => {
    // Global auto-load wins: skip the per-sender lookup and show images now.
    if (autoLoadImages) {
      setImagesAllowed(true)
      return
    }
    setImagesAllowed(false)
    void api.isImageAllowed(accountId, sender).then(setImagesAllowed)
  }, [accountId, msg.id, sender, autoLoadImages])

  useEffect(() => {
    onPreviewChange?.(msg.id, preview !== null)
    // Unmount-close: if this message view goes away while a preview is open
    // (thread switch, list refresh), make sure the parent hears "closed".
    return () => onPreviewChange?.(msg.id, false)
  }, [preview, msg.id, onPreviewChange])

  const allowSender = () => void api.allowImages(accountId, sender).then(() => setImagesAllowed(true))

  return (
    <div className="border-b border-[var(--hairline)] pb-7 last:border-b-0">
      <div className="flex flex-wrap items-start gap-4">
        <div
          className="flex size-10 shrink-0 items-center justify-center rounded-full text-[18px] text-white"
          style={{ background: hashColor(msg.from) }}
        >
          {name.charAt(0).toUpperCase()}
        </div>
        <div className="min-w-[240px] flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-[14px] font-bold text-[var(--text-1)]">{name}</span>
            <span className="text-[12px] text-[var(--text-2)]">&lt;{sender}&gt;</span>
          </div>
          <button
            type="button"
            onClick={() => setDetailsOpen((o) => !o)}
            aria-expanded={detailsOpen}
            className="mt-0.5 flex items-center gap-1 whitespace-nowrap text-[12px] text-[var(--text-2)]"
          >
            {t('reader.toMe')}
            <svg
              width="14"
              height="14"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              className={detailsOpen ? 'rotate-180' : undefined}
            >
              <polyline points="6 9 12 15 18 9" />
            </svg>
          </button>
          {detailsOpen && (
            <div className="mt-1 space-y-0.5 text-[12px] text-[var(--text-2)]">
              <div>{t('reader.fromLine', { name, email: sender })}</div>
              <div>{t('reader.toLine', { value: msg.to })}</div>
              {msg.cc && <div>{t('reader.ccLine', { value: msg.cc })}</div>}
            </div>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-0.5">
          <span className="mr-2 text-[12px] text-[var(--text-2)]">{new Date(msg.headerDate ?? msg.date).toLocaleString()}</span>
          {onToggleStar && (
            <button
              onClick={onToggleStar}
              title={starred ? t('reader.unstar') : t('reader.star')}
              className="flex size-9 items-center justify-center rounded-full hover:bg-[var(--hover)]"
              style={{ color: starred ? '#f9ab00' : 'var(--text-2)' }}
            >
              {starred ? <StarFilled size={18} /> : <Star size={18} />}
            </button>
          )}
          {onReply && (
            <button
              onClick={() => onReply(msg, false)}
              title={t('reader.reply')}
              className="flex size-9 items-center justify-center rounded-full text-[var(--text-2)] hover:bg-[var(--hover)]"
            >
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <polyline points="9 17 4 12 9 7" />
                <path d="M20 18v-2a4 4 0 0 0-4-4H4" />
              </svg>
            </button>
          )}
          {onReply && (
            <button
              onClick={() => onReply(msg, true)}
              title={t('reader.replyAll')}
              className="flex size-9 items-center justify-center rounded-full text-[var(--text-2)] hover:bg-[var(--hover)]"
            >
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <polyline points="7 17 2 12 7 7" />
                <polyline points="12 17 7 12 12 7" />
                <path d="M22 18v-2a4 4 0 0 0-4-4H2" />
              </svg>
            </button>
          )}
          <LabelsMenu thread={thread} labels={labels} onSetLabels={onSetLabels} openSignal={labelsSignal} />
        </div>
      </div>
      {!imagesAllowed && msg.bodyHtml && (
        <button onClick={allowSender} className="mt-1 ml-14 rounded-md px-2 py-1 text-sm text-[var(--text-2)] hover:bg-[var(--hover)]">
          {t('reader.loadImages', { sender })}
        </button>
      )}
      <div className="mt-[22px] pl-14">
        {above && <AttachmentList accountId={accountId} messageId={msg.id} attachments={msg.attachments} onPreview={setPreview} className="mb-6" />}
        <MessageBody html={msg.bodyHtml} text={msg.bodyText} imagesAllowed={imagesAllowed} />
        {!above && <AttachmentList accountId={accountId} messageId={msg.id} attachments={msg.attachments} onPreview={setPreview} className="mt-6" />}
        <div className="mt-7 flex gap-3">
          {onReply && (
            <button
              onClick={() => onReply(msg, false)}
              className="flex items-center gap-2 rounded-[18px] border border-[var(--hairline-strong)] bg-[var(--surface)] px-[22px] py-[9px] text-[14px] text-[var(--text-1)] hover:bg-[var(--accent-soft)]"
            >
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" style={{ color: 'var(--accent)' }} strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <polyline points="9 17 4 12 9 7" />
                <path d="M20 18v-2a4 4 0 0 0-4-4H4" />
              </svg>
              {t('reader.reply')}
            </button>
          )}
          {onForward && (
            <button
              onClick={() => onForward(msg)}
              className="flex items-center gap-2 rounded-[18px] border border-[var(--hairline-strong)] bg-[var(--surface)] px-[22px] py-[9px] text-[14px] text-[var(--text-1)] hover:bg-[var(--accent-soft)]"
            >
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" style={{ color: 'var(--accent)' }} strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <polyline points="15 17 20 12 15 7" />
                <path d="M4 18v-2a4 4 0 0 1 4-4h12" />
              </svg>
              {t('reader.forward')}
            </button>
          )}
        </div>
      </div>
      {preview && (
        <AttachmentPreview
          key={preview.attachmentId}
          accountId={accountId}
          messageId={msg.id}
          attachment={preview}
          onClose={() => setPreview(null)}
        />
      )}
    </div>
  )
}

function EmptyReader() {
  const t = useT()
  return (
    <div className="flex h-full flex-col items-center justify-center gap-4 text-[#bdc1c6]">
      <svg width="64" height="64" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" strokeLinejoin="round">
        <rect x="2" y="4" width="20" height="16" rx="2" />
        <path d="M2 6l10 7 10-7" />
      </svg>
      <div className="text-[15px] text-[var(--text-3)]">{t('reader.empty')}</div>
    </div>
  )
}

export function ThreadReader({
  accountId,
  thread,
  messages,
  labels,
  view,
  autoLoadImages,
  attachmentsPosition = 'top',
  onReply,
  onForward,
  onSetLabels,
  onArchive,
  onToggleStar,
  onOverlayChange,
  labelsSignal,
  readerWidth = 'full',
  loading,
  inlineComposer,
}: {
  accountId: number
  thread: ThreadRow | null
  messages: MessageRow[] | null
  labels: LabelRow[]
  view: View
  autoLoadImages: boolean
  attachmentsPosition?: AttachmentsPosition
  onReply?: (msg: MessageRow, all: boolean) => void
  onForward?: (msg: MessageRow) => void
  onSetLabels: (add: string[], remove: string[]) => void
  onArchive?: (threadId: string) => void
  onToggleStar?: (t: ThreadRow) => void
  // Reports whether ANY message's attachment-preview overlay is currently
  // open, so the caller can suppress shortcuts behind it the same way it
  // already does for the cheat-sheet overlay.
  onOverlayChange?: (open: boolean) => void
  labelsSignal?: number
  readerWidth?: ReaderWidth
  // A thread open is in flight (`thread`/`messages` are still null): show a
  // spinner rather than the empty-reader artwork.
  loading?: boolean
  /**
   * The composer, rendered inline under the last message instead of as a floating
   * window — Gmail's reply rhythm. The caller decides when a compose belongs to
   * this thread; the reader only supplies the slot.
   */
  inlineComposer?: ReactNode
}) {
  const t = useT()
  // A thread can have several messages, each owning its own preview state;
  // aggregate per-message open/closed reports into a single boolean.
  const openPreviewIdsRef = useRef<Set<string>>(new Set())
  // A reply opens at the bottom of a conversation that may be taller than the
  // pane; bring it into view so the cursor is not somewhere off screen.
  const inlineComposerRef = useRef<HTMLDivElement>(null)
  const hasInlineComposer = Boolean(inlineComposer)
  useEffect(() => {
    if (hasInlineComposer) inlineComposerRef.current?.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
  }, [hasInlineComposer])
  const handlePreviewChange = useCallback(
    (messageId: string, open: boolean) => {
      const ids = openPreviewIdsRef.current
      const wasOpen = ids.size > 0
      if (open) ids.add(messageId)
      else ids.delete(messageId)
      const isOpen = ids.size > 0
      if (isOpen !== wasOpen) onOverlayChange?.(isOpen)
    },
    [onOverlayChange],
  )
  // Opening a thread hits Gmail on a cache miss, so the pane can sit empty for
  // a moment: show a spinner there instead of the "nothing selected" artwork,
  // which otherwise reads as "your click did nothing".
  const spinnerReady = useDelayedFlag(Boolean(loading))
  const readerPlaceholder = loadPlaceholder({
    hasContent: Boolean(thread && messages),
    loading: Boolean(loading),
    spinnerReady,
  })

  if (!thread || !messages) {
    return (
      <div className="flex-1 overflow-x-hidden overflow-y-auto bg-[var(--surface)]">
        {readerPlaceholder === 'spinner' ? (
          <div className="flex h-full items-center justify-center">
            <LoadingBlock label={t('loading.thread')} padding="20px" />
          </div>
        ) : readerPlaceholder === 'empty' ? (
          <EmptyReader />
        ) : null}
      </div>
    )
  }

  const chip = folderChipFor(view, thread, labels, t)
  const removeChip = () => {
    if (chip.kind === 'inbox') onArchive?.(thread.id)
    else if (chip.kind === 'label') onSetLabels([], [chip.labelId])
  }
  const starred = thread.labelIds.includes('STARRED')

  return (
    <div className="flex-1 overflow-x-hidden overflow-y-auto bg-[var(--surface)]" aria-busy={loading || undefined}>
      {/* Opening another thread keeps this one on screen, so the wait needs its
          own marker: a pill that floats over the top of the pane (sticky, so it
          stays put if the reader is scrolled) until the new thread lands. */}
      {readerPlaceholder === 'content' && spinnerReady && (
        // h-0: the pill floats out of a zero-height sticky strip, so showing it
        // never pushes the message down.
        <div className="pointer-events-none sticky top-0 z-10 flex h-0 justify-center" role="status" aria-live="polite">
          <span className="toast-in mt-2 flex items-center gap-2 rounded-full border border-[var(--hairline-strong)] bg-[var(--surface)] px-3 py-1.5 text-xs text-[var(--text-2)] shadow-sm">
            <Spinner size={12} /> {t('loading.thread')}
          </span>
        </div>
      )}
      <div
        key={thread.id}
        className="fade-in px-6 pt-4 pb-10"
        style={{ maxWidth: readerMaxWidth(readerWidth), marginInline: readerWidth === 'comfortable' ? 'auto' : undefined }}
      >
        <div className="mb-[18px]">
          <div className="min-w-0 flex-1 text-[22px] font-normal text-[var(--text-1)]">{thread.subject || t('common.noSubject')}</div>
          <span className="mt-3 inline-flex items-center gap-1.5 rounded bg-[var(--hairline)] px-2 py-[3px] text-[12px] text-[var(--text-2)]">
            {chip.label}
            {chip.kind !== 'none' && (
              <button type="button" onClick={removeChip} className="flex cursor-pointer items-center" aria-label={t('reader.removeChip', { label: chip.label })}>
                <Close size={14} />
              </button>
            )}
          </span>
        </div>
        {messages.map((m, i) => (
          <MessageView
            key={m.id}
            accountId={accountId}
            msg={m}
            thread={thread}
            labels={labels}
            starred={starred}
            autoLoadImages={autoLoadImages}
            attachmentsPosition={attachmentsPosition}
            onReply={onReply}
            onForward={onForward}
            onToggleStar={onToggleStar ? () => onToggleStar(thread) : undefined}
            onSetLabels={onSetLabels}
            onPreviewChange={handlePreviewChange}
            labelsSignal={i === messages.length - 1 ? labelsSignal : undefined}
          />
        ))}
        {inlineComposer && (
          <div ref={inlineComposerRef} className="mt-4">
            {inlineComposer}
          </div>
        )}
      </div>
    </div>
  )
}
