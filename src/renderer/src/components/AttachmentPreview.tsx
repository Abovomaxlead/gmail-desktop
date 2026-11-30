/**
 * Full-screen modal overlay for previewing a message attachment (image, PDF,
 * audio, video, or text) fetched over IPC as base64 and rendered from a blob
 * URL. Large attachments require an explicit "Preview anyway" click instead
 * of auto-fetching; unsupported types and failures fall back to a download
 * card with retry.
 */

import { useEffect, useMemo, useState, type ReactNode } from 'react'
import type { AttachmentMeta } from '../../../shared/types'
import { api } from '../api'
import { useT } from '../i18n'
import { downloadAttachment, saveBlob } from '../lib/download'
import { formatSize } from '../lib/formatSize'
import { previewKind } from '../lib/previewKind'
import { Close } from './icons'
import { Spinner } from './Spinner'

// Above this size the overlay does not auto-fetch (base64 over IPC is
// expensive); the user gets an explicit Preview button instead.
const SIZE_GUARD_BYTES = 20 * 1024 * 1024
// Text previews render at most this many bytes, with a truncation note.
const TEXT_PREVIEW_BYTES = 1024 * 1024

type FetchState =
  | { phase: 'idle' }
  | { phase: 'loading' }
  | { phase: 'error' }
  | { phase: 'ready'; bytes: Uint8Array<ArrayBuffer> }

export function AttachmentPreview({
  accountId,
  messageId,
  attachment,
  onClose,
}: {
  accountId: number
  messageId: string
  attachment: AttachmentMeta
  onClose: () => void
}) {
  const t = useT()
  const kind = previewKind(attachment.mimeType, attachment.filename)
  const [state, setState] = useState<FetchState>({ phase: 'idle' })
  const [blobUrl, setBlobUrl] = useState<string | null>(null)
  // wanted: previewable files under the size guard fetch immediately; large
  // ones wait for the explicit Preview click. attempt: bumped by Retry.
  const [wanted, setWanted] = useState(kind !== null && attachment.sizeBytes <= SIZE_GUARD_BYTES)
  const [attempt, setAttempt] = useState(0)

  useEffect(() => {
    if (!wanted) return
    let cancelled = false
    setState({ phase: 'loading' })
    api.getAttachment(accountId, messageId, attachment.attachmentId).then(
      (base64) => {
        if (cancelled) return
        setState({ phase: 'ready', bytes: Uint8Array.from(atob(base64), (c) => c.charCodeAt(0)) })
      },
      () => {
        if (!cancelled) setState({ phase: 'error' })
      },
    )
    return () => {
      cancelled = true
    }
  }, [wanted, attempt, accountId, messageId, attachment.attachmentId])

  // Blob URL lifecycle: created when bytes arrive, revoked by the effect
  // cleanup when the overlay unmounts (close) or the attachment changes.
  // A file previewed by extension fallback may carry application/octet-stream;
  // the PDF iframe strictly needs application/pdf, so derive it from `kind`.
  // Text renders straight from decoded bytes (see `text` below) and must
  // never get a navigable blob URL: minting one for an HTML attachment would
  // create a live app-origin text/html blob wrapping attacker markup, which
  // combined with the relaxed blob: subframe-navigation gate is navigable.
  useEffect(() => {
    if (state.phase !== 'ready' || kind === null || kind === 'text') return
    const type = kind === 'pdf' ? 'application/pdf' : attachment.mimeType || 'application/octet-stream'
    const url = URL.createObjectURL(new Blob([state.bytes], { type }))
    setBlobUrl(url)
    return () => {
      URL.revokeObjectURL(url)
      setBlobUrl(null)
    }
  }, [state, kind, attachment.mimeType])

  // Capture phase + stopPropagation (LabelsMenu pattern): while the overlay
  // is open it owns Escape exclusively, so App's bubble-phase shortcut
  // router never sees the keystroke and can't also close the open thread.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      e.stopPropagation()
      onClose()
    }
    document.addEventListener('keydown', onKeyDown, { capture: true })
    return () => document.removeEventListener('keydown', onKeyDown, { capture: true })
  }, [onClose])

  // Preview-then-download costs one fetch: reuse the bytes when we have them.
  const download = () => {
    if (state.phase === 'ready') {
      saveBlob(
        new Blob([state.bytes], { type: attachment.mimeType || 'application/octet-stream' }),
        attachment.filename,
      )
    } else {
      void downloadAttachment(accountId, messageId, attachment)
    }
  }

  const text = useMemo(() => {
    if (kind !== 'text' || state.phase !== 'ready') return null
    const truncated = state.bytes.length > TEXT_PREVIEW_BYTES
    const slice = truncated ? state.bytes.subarray(0, TEXT_PREVIEW_BYTES) : state.bytes
    return { value: new TextDecoder('utf-8').decode(slice), truncated }
  }, [kind, state])

  const size = formatSize(attachment.sizeBytes, t)

  const fileCard = (message: string, withPreviewButton: boolean) => (
    <div className="flex max-w-md flex-col items-center gap-3 rounded-2xl bg-[var(--surface)] px-10 py-8 text-center">
      <span className="flex size-14 items-center justify-center rounded-xl bg-[#e8f0fe] text-[#0b57d0]">
        <svg width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
          <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
          <polyline points="14 2 14 8 20 8" />
        </svg>
      </span>
      <div className="max-w-full truncate text-[14px] text-[var(--text-1)]">{attachment.filename}</div>
      <div className="text-[12px] text-[var(--text-3)]">{size}</div>
      <div className="text-[13px] text-[var(--text-2)]">{message}</div>
      <div className="mt-2 flex gap-3">
        {withPreviewButton && (
          <button
            type="button"
            onClick={() => setWanted(true)}
            className="rounded-[18px] border border-[var(--hairline-strong)] px-[22px] py-[9px] text-[14px] text-[var(--text-1)] hover:bg-[var(--accent-soft)]"
          >
            {t('preview.previewAnyway')}
          </button>
        )}
        <button
          type="button"
          onClick={download}
          className="rounded-[18px] bg-[var(--accent)] px-[22px] py-[9px] text-[14px] text-white hover:opacity-90"
        >
          {t('preview.download')}
        </button>
      </div>
    </div>
  )

  let body: ReactNode
  if (state.phase === 'ready' && kind === 'text' && text !== null) {
    body = (
      <div className="flex h-full w-full max-w-4xl flex-col gap-2">
        {text.truncated && <div className="text-center text-[12px] text-white/80">{t('preview.truncated')}</div>}
        <pre className="min-h-0 flex-1 overflow-auto rounded-lg bg-white p-4 font-mono text-[12px] leading-relaxed whitespace-pre-wrap text-[#202124]">
          {text.value}
        </pre>
      </div>
    )
  } else if (state.phase === 'ready' && kind !== null && blobUrl !== null) {
    if (kind === 'image') {
      body = <img src={blobUrl} alt={attachment.filename} className="max-h-full max-w-full object-contain" />
    } else if (kind === 'pdf') {
      // Deliberately NOT sandboxed: Chromium refuses to render PDFs in
      // sandboxed frames (it downloads instead), and the framed content is a
      // same-origin blob we minted with type application/pdf — the only
      // execution surface is Chromium's own PDF viewer.
      body = <iframe src={blobUrl} title={attachment.filename} className="h-full w-full rounded-lg border-0 bg-white" />
    } else if (kind === 'audio') {
      body = <audio controls src={blobUrl} className="w-full max-w-xl" />
    } else {
      body = <video controls src={blobUrl} className="max-h-full max-w-full" />
    }
  } else if (
    state.phase === 'loading' ||
    (wanted && state.phase === 'idle') ||
    (state.phase === 'ready' && kind !== null)
  ) {
    // Covers the one-render gap between wanting a preview and the fetch
    // effect starting (idle+wanted), and between bytes arriving and the
    // blob-URL effect committing (ready+kind).
    body = (
      <div className="flex flex-col items-center gap-3 text-white/90">
        <Spinner size={32} />
        <div className="text-[13px]">{t('preview.loading', { filename: attachment.filename })}</div>
      </div>
    )
  } else if (state.phase === 'error') {
    body = (
      <div className="flex flex-col items-center gap-3 text-white/90">
        <div className="text-[13px]">{t('preview.error')}</div>
        <button
          type="button"
          onClick={() => setAttempt((a) => a + 1)}
          className="rounded-[18px] border border-white/40 px-[22px] py-[9px] text-[14px] hover:bg-white/10"
        >
          {t('preview.retry')}
        </button>
      </div>
    )
  } else if (kind === null) {
    body = fileCard(t('preview.none'), false)
  } else {
    // idle + previewable + over the size guard
    body = fileCard(t('preview.tooLarge', { size }), true)
  }

  return (
    <div
      className="fixed inset-0 z-50 flex flex-col bg-black/80"
      role="dialog"
      aria-modal="true"
      aria-label={t('preview.title', { filename: attachment.filename, size })}
    >
      <div className="flex shrink-0 items-center gap-3 px-4 py-3 text-white">
        <div className="min-w-0 flex-1 truncate text-[14px]">
          {t('preview.title', { filename: attachment.filename, size })}
        </div>
        <button
          type="button"
          onClick={download}
          className="rounded-full border border-white/40 px-4 py-1.5 text-[13px] hover:bg-white/10"
        >
          {t('preview.download')}
        </button>
        <button
          type="button"
          onClick={onClose}
          aria-label={t('preview.close')}
          className="flex size-9 items-center justify-center rounded-full hover:bg-white/10"
        >
          <Close size={18} />
        </button>
      </div>
      <div className="flex min-h-0 flex-1 items-center justify-center p-6">{body}</div>
    </div>
  )
}
