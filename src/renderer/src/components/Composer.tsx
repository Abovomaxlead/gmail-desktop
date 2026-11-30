/**
 * Compose window: to/cc/bcc/subject fields, a contentEditable rich-text body,
 * file attachments, and send/discard controls. Autosaves the in-progress
 * message as a draft (debounced) via `api.saveDraft`, and can be seeded for
 * new-compose, reply, or forward flows via the `seed` prop. The chrome mirrors
 * Gmail's docked compose window — minimize / full-screen header controls, a
 * toggleable formatting row behind the "Aa" button, and the bottom toolbar.
 */

import { useEffect, useRef, useState } from 'react'
import type { ComposeAttachment, ComposePayload, ComposeSeed, ComposeTemplate, LabelRow } from '../../../shared/types'
import { formatAddress, splitAddresses } from '../../../shared/address'
import { normalizeWebUrl } from '../../../shared/urls'
import { templateEventUrl } from '../../../shared/calendarUrl'
import { api } from '../api'
import { useT } from '../i18n'
import {
  AlignCenter,
  AlignLeft,
  AlignRight,
  Attach,
  Bold,
  CalendarAdd,
  Check,
  ChevronDown,
  ChevronRight,
  Close,
  Dash,
  DotsVertical,
  Drive,
  Emoji,
  Expand,
  Image,
  Indent,
  Italic,
  Layout,
  Link,
  ListBullet,
  ListNumber,
  Outdent,
  Pen,
  PersonAdd,
  PlainText,
  Print,
  Quote,
  RemoveFormat,
  SpellCheck,
  Strikethrough,
  Tag,
  Trash,
  Underline,
} from './icons'
import { RecipientField } from './RecipientField'
import { findAlias, sendableAliases, type SendAsAlias } from '../../../shared/sendAs'
import { MAX_MESSAGE_BYTES, wouldExceedLimit } from '../../../shared/attachmentLimits'
import { formatSize } from '../lib/formatSize'
import { chipToRemove, decorateChips, driveChipHtml, stripComposeOnly } from './compose/driveChip'
import { DrivePicker } from './compose/DrivePicker'
import { escapeAttr, escapeHtml } from './compose/escape'
import { ImagePopover } from './compose/ImagePopover'
import { LabelMenu } from './compose/LabelMenu'
import { LayoutPicker } from './compose/LayoutPicker'
import { LinkPopover } from './compose/LinkPopover'
import { applyTemplate, hasContentBeyondSignature, stripSignatureBlock } from './compose/templates'
import { TimeSlotPicker } from './compose/TimeSlotPicker'
import { useComposeBody } from './compose/useComposeBody'

function fileToBase64(f: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader()
    r.onload = () => resolve((r.result as string).split(',')[1] ?? '')
    r.onerror = () => reject(r.error)
    r.readAsDataURL(f)
  })
}

// document.execCommand is deprecated but still the pragmatic choice for a
// v1 contentEditable toolbar; no external editor dependency.
function format(command: string, value?: string): void {
  document.execCommand(command, false, value)
}

// A small, safe emoji palette for the toolbar's emoji popover. Under native
// Windows Electron the OS emoji font renders these; execCommand inserts the
// chosen glyph at the current caret in the body.
const EMOJI = [
  '😀', '😃', '😄', '😁', '😅', '😂', '🙂', '😉', '😊', '😍',
  '😎', '🤔', '👍', '👎', '🙏', '🎉', '❤️', '🔥', '✅', '👏',
]

// Shared button styling.
const HEAD_BTN =
  'flex h-7 w-7 items-center justify-center rounded-full text-[var(--text-2)] hover:bg-[var(--hover)]'
const TOOL_BTN =
  'flex h-8 w-8 flex-none items-center justify-center rounded-full text-[var(--text-2)] hover:bg-[var(--hover)]'
const FMT_BTN =
  'flex h-8 w-8 flex-none items-center justify-center rounded text-[var(--text-2)] hover:bg-[var(--hover)]'

export function Composer({
  accountId,
  fromEmail,
  aliases = [],
  inline = false,
  seed,
  signatureHtml,
  onSend,
  onClose,
  onDiscard,
}: {
  accountId: number
  fromEmail: string
  /**
   * The account's sendable send-as aliases. The From picker appears only when
   * there are at least two — a single-address account keeps today's chrome.
   */
  aliases?: SendAsAlias[]
  /**
   * Render as a block inside the thread reader instead of a floating window
   * (Gmail's inline reply). Drops the window chrome — minimize, full-screen and
   * the fixed positioning make no sense in the flow of a conversation.
   */
  inline?: boolean
  seed: ComposeSeed | null
  /** Resolved signature markup, for the "insert signature" toolbar button. */
  signatureHtml?: string
  onSend: (p: ComposePayload) => void
  onClose: () => void
  onDiscard?: (draftId: string) => void
}) {
  const t = useT()
  // The chosen From address (bare email). The seed carries it for a reply, so a
  // mail that arrived at info@ is answered from info@.
  const [from, setFrom] = useState(seed?.from ?? fromEmail)
  const [to, setTo] = useState(seed?.to ?? '')
  const [cc, setCc] = useState(seed?.cc ?? '')
  const [bcc, setBcc] = useState(seed?.bcc ?? '')
  const [subject, setSubject] = useState(seed?.subject ?? '')
  const [attachments, setAttachments] = useState<ComposeAttachment[]>(seed?.attachments ?? [])
  const [draftId, setDraftId] = useState<string | null>(seed?.draftId ?? null)

  // Recipient rows: Cc/Bcc start visible only when the seed already carries them.
  const [showCc, setShowCc] = useState(Boolean(seed?.cc))
  const [showBcc, setShowBcc] = useState(Boolean(seed?.bcc))
  // Window chrome state (mirrors Gmail's minimize / full-screen affordances).
  const [minimized, setMinimized] = useState(false)
  const [maximized, setMaximized] = useState(false)
  // Formatting row toggled by the "Aa" button; transient popovers for the
  // emoji palette and the send split-button menu.
  const [showFormatting, setShowFormatting] = useState(false)
  const [emojiOpen, setEmojiOpen] = useState(false)
  // A file drag hovering the composer, and the message shown when an attachment
  // would push the draft past Gmail's size limit.
  const [dragging, setDragging] = useState(false)
  const [sizeError, setSizeError] = useState<string | null>(null)
  const [sendMenuOpen, setSendMenuOpen] = useState(false)
  const [moreOpen, setMoreOpen] = useState(false)
  // "Insert link" popover: replaces window.prompt (unsupported in Electron).
  // Holds the display text + web address; the caret position at the moment the
  // popover opened is stashed by useComposeBody so the anchor lands where the
  // user was typing rather than at the start of the body.
  const [linkOpen, setLinkOpen] = useState(false)
  const [linkText, setLinkText] = useState('')
  const [linkUrl, setLinkUrl] = useState('')
  const [linkError, setLinkError] = useState(false)
  // "Insert photo" popover: same reasoning as the link popover above — Electron
  // does not support window.prompt, so this replaces it with an in-app field.
  const [imageOpen, setImageOpen] = useState(false)
  const [imageUrl, setImageUrl] = useState('')
  const [imageError, setImageError] = useState(false)
  // "Insert from Drive" picker: recent files + debounced search, owned by
  // DrivePicker itself. Picking a file inserts a link chip — never a
  // download or an attachment.
  const [driveOpen, setDriveOpen] = useState(false)
  // "Propose times" picker: reads the account's open calendar slots and
  // inserts the chosen ones as prefilled Google Calendar links. Proposals
  // only — nothing is booked or held (see TimeSlotPicker's header comment).
  const [slotsOpen, setSlotsOpen] = useState(false)
  // Layout picker: built-in templates + the user's own saved layouts, loaded
  // lazily from the store each time the picker opens.
  const [layoutOpen, setLayoutOpen] = useState(false)
  const [templates, setTemplates] = useState<ComposeTemplate[]>([])
  // "More options" menu toggles: plain-text mode hides the rich-text controls;
  // spell-check drives the body's native spellcheck (on by default, like Gmail).
  const [plainText, setPlainText] = useState(false)
  const [spellcheck, setSpellcheck] = useState(true)
  // Labels submenu: labels cannot be applied until the message is sent (it
  // doesn't exist yet), so the choice just rides along on the payload — the
  // outbox sender applies it via messages.modify once the send is confirmed.
  const [labelMenuOpen, setLabelMenuOpen] = useState(false)
  const [labelIds, setLabelIds] = useState<string[]>(seed?.labelIds ?? [])
  const [labels, setLabels] = useState<LabelRow[]>([])

  const draftIdRef = useRef(draftId)
  draftIdRef.current = draftId
  // Mirrored into refs on every render so any debounce callback scheduled
  // by an earlier render still reads the latest values instead of closing
  // over stale state (e.g. an attachment added right before the timer fires).
  const fromRef = useRef(from)
  fromRef.current = from
  const toRef = useRef(to)
  toRef.current = to
  const ccRef = useRef(cc)
  ccRef.current = cc
  const bccRef = useRef(bcc)
  bccRef.current = bcc
  const subjectRef = useRef(subject)
  subjectRef.current = subject
  const attachmentsRef = useRef(attachments)
  attachmentsRef.current = attachments
  const labelIdsRef = useRef(labelIds)
  labelIdsRef.current = labelIds
  const bodyRef = useRef<HTMLDivElement>(null)
  // Owns the compose caret for every insert path: each popover's field or
  // checkbox steals focus, so the caret has to be captured when the popover
  // opens and restored before inserting. Also the only place the body is
  // replaced wholesale, so that stays on the undo stack too.
  const body = useComposeBody(bodyRef)
  // Purely a UI proxy for the hidden native file input below (click-through
  // for the styled attach button) — uninvolved in autosave/send/discard.
  const fileInputRef = useRef<HTMLInputElement>(null)
  const saveTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  // Flipped to true by send()/discard() so an autosave timer that already
  // fired (or fires late) doesn't resurrect a local draft row after close.
  const closedRef = useRef(false)

  useEffect(() => {
    // Seed the body once on mount. `seed.html` carries the signature for a
    // brand-new message (App.newComposeSeed) and the quoted text for a
    // reply/forward, so the signature is always shown when one exists.
    if (seed?.html && bodyRef.current) {
      bodyRef.current.innerHTML = seed.html
      // Chips were saved stripped of their remove control; give it back, or a
      // reopened draft would show chips that cannot be clicked away.
      decorateChips(bodyRef.current, t)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => () => clearTimeout(saveTimer.current), [])

  // Load saved templates lazily, each time the layout picker opens, so a
  // template saved elsewhere shows up without the composer needing a global
  // store subscription.
  useEffect(() => {
    if (layoutOpen) void api.listTemplates().then(setTemplates)
  }, [layoutOpen])

  // Load the account's labels lazily, each time the labels submenu opens —
  // same reasoning as the templates load above.
  useEffect(() => {
    if (labelMenuOpen) void api.listLabels(accountId).then(setLabels)
  }, [labelMenuOpen, accountId])

  // Aliases the picker offers, in the shared canonical order. Computed here (not
  // by the caller) so the picker and the send guard agree on what is sendable.
  const pickable = sendableAliases(aliases)

  /**
   * Switch the From address. Gmail also swaps the signature to the one belonging
   * to the new alias; the seeded body wraps it in <div data-signature="1">, so
   * rewriting just that block leaves everything the user typed untouched. A body
   * with no signature block (reply/forward, or an account without a signature) is
   * left alone rather than having a signature pushed into it.
   */
  const changeFrom = (nextEmail: string): void => {
    setFrom(nextEmail)
    fromRef.current = nextEmail
    const block = bodyRef.current?.querySelector('[data-signature]')
    const next = findAlias(aliases, nextEmail)?.signature ?? ''
    if (block && next.trim()) block.innerHTML = next
    scheduleAutosave()
  }

  const currentPayload = (): ComposePayload => ({
    // Send the alias with its display name when we know one, so the recipient
    // sees "Info Desk <info@corp.com>" rather than a bare address. Falls back to
    // the plain account address when no alias list is available.
    from: (() => {
      const alias = findAlias(aliases, fromRef.current)
      return alias ? formatAddress({ name: alias.displayName, email: alias.email }) : fromRef.current
    })(),
    to: splitAddresses(toRef.current),
    cc: splitAddresses(ccRef.current),
    bcc: splitAddresses(bccRef.current),
    subject: subjectRef.current,
    // Composer-only furniture (a Drive chip's remove button) must reach
    // neither the recipient nor the saved draft. innerText needs no such
    // filtering: those controls are drawn as SVG and contribute no text.
    html: stripComposeOnly(bodyRef.current?.innerHTML ?? ''),
    text: bodyRef.current?.innerText ?? '',
    attachments: attachmentsRef.current,
    threadId: seed?.threadId,
    inReplyTo: seed?.inReplyTo || undefined,
    references: seed?.references || undefined,
    draftId: draftIdRef.current ?? undefined,
    labelIds: labelIdsRef.current.length > 0 ? labelIdsRef.current : undefined,
  })

  const scheduleAutosave = (): void => {
    clearTimeout(saveTimer.current)
    saveTimer.current = setTimeout(() => {
      if (closedRef.current) return
      void api
        .saveDraft(accountId, draftIdRef.current, currentPayload())
        .then(setDraftId)
        .catch((e) => console.warn('draft autosave failed', e))
    }, 3000)
  }

  /**
   * Attach files, from the file picker, a drop, or a paste. Gmail's 25 MB ceiling
   * is checked against the raw File sizes BEFORE reading them, so a 300 MB video
   * is refused instantly instead of being base64-encoded into memory and then
   * failing at the API once the composer has already closed.
   */
  const addFiles = async (files: FileList | File[] | null): Promise<void> => {
    if (!files) return
    const list = [...files]
    if (list.length === 0) return
    if (wouldExceedLimit(attachmentsRef.current, list.map((f) => f.size))) {
      setSizeError(t('composer.attachTooLarge', { limit: formatSize(MAX_MESSAGE_BYTES, t) }))
      return
    }
    setSizeError(null)
    const added = await Promise.all(
      list.map(async (f) => ({
        filename: f.name,
        mimeType: f.type || 'application/octet-stream',
        contentBase64: await fileToBase64(f),
      })),
    )
    setAttachments((cur) => [...cur, ...added])
    scheduleAutosave()
  }

  // Files dropped onto the composer. Drag state is tracked with a counter
  // because dragenter/dragleave also fire for every child element crossed.
  const dragDepth = useRef(0)

  const onDragEnter = (e: React.DragEvent): void => {
    if (![...e.dataTransfer.types].includes('Files')) return
    e.preventDefault()
    dragDepth.current += 1
    setDragging(true)
  }

  const onDragLeave = (): void => {
    dragDepth.current = Math.max(0, dragDepth.current - 1)
    if (dragDepth.current === 0) setDragging(false)
  }

  const onDrop = (e: React.DragEvent): void => {
    if (![...e.dataTransfer.types].includes('Files')) return
    e.preventDefault()
    dragDepth.current = 0
    setDragging(false)
    void addFiles(e.dataTransfer.files)
  }

  /**
   * Pasting a screenshot attaches it. Gmail inlines pasted images in the body as
   * CID parts; the MIME builder has no multipart/related support yet, so this
   * attaches instead of inlining — the image still reaches the recipient. Text
   * pastes are left to the browser's own handling.
   */
  const onPasteBody = (e: React.ClipboardEvent): void => {
    const files = [...(e.clipboardData?.files ?? [])].filter((f) => f.type.startsWith('image/'))
    if (files.length === 0) return
    e.preventDefault()
    void addFiles(files)
  }

  const send = (): void => {
    if (splitAddresses(to).length === 0) {
      alert(t('composer.needRecipient'))
      return
    }
    // A draft saved by an older build (or one whose attachments were added
    // before this check existed) can still be over the limit — refuse here too
    // rather than queueing a send Gmail will reject.
    if (wouldExceedLimit(attachmentsRef.current, [])) {
      setSizeError(t('composer.attachTooLarge', { limit: formatSize(MAX_MESSAGE_BYTES, t) }))
      return
    }
    closedRef.current = true
    clearTimeout(saveTimer.current)
    onSend(currentPayload())
    onClose()
  }

  const discard = (): void => {
    closedRef.current = true
    clearTimeout(saveTimer.current)
    if (draftIdRef.current) onDiscard?.(draftIdRef.current)
    onClose()
  }

  const insertEmoji = (e: string): void => {
    bodyRef.current?.focus()
    format('insertText', e)
    setEmojiOpen(false)
    scheduleAutosave()
  }

  // Open the link popover, capturing the current in-body selection so it can
  // be restored on apply, and pre-filling the display text with any selected
  // text (Gmail-style).
  const openLinkDialog = (): void => {
    const range = body.captureRange()
    setLinkText(range ? range.toString() : '')
    setLinkUrl('')
    setLinkError(false)
    setLinkOpen(true)
  }

  // Insert (or wrap the selection in) an anchor from the popover fields.
  // mailto: is handled before the web-address guard since normalizeWebUrl
  // only accepts http/https.
  const applyLink = (): void => {
    const raw = linkUrl.trim()
    if (!raw) return
    const href = /^mailto:/i.test(raw) ? raw : normalizeWebUrl(raw)
    if (!href) {
      setLinkError(true)
      return
    }
    const text = linkText.trim() || raw
    body.insertHtml(
      `<a href="${escapeAttr(href)}" target="_blank" rel="noopener noreferrer">${escapeHtml(text)}</a>`,
    )
    setLinkOpen(false)
    setLinkError(false)
    scheduleAutosave()
  }

  // Open the "insert photo" popover, mirroring the link popover above.
  const openImageDialog = (): void => {
    body.captureRange()
    setImageUrl('')
    setImageError(false)
    setImageOpen(true)
  }

  const applyImage = (): void => {
    const src = normalizeWebUrl(imageUrl)
    if (!src) {
      setImageError(true)
      return
    }
    body.insertHtml(`<img src="${escapeAttr(src)}" alt="">`)
    setImageOpen(false)
    scheduleAutosave()
  }

  const revealRecipients = (): void => {
    setShowCc(true)
    setShowBcc(true)
  }

  const insertSignature = (): void => {
    if (!signatureHtml) return
    bodyRef.current?.focus()
    format('insertHTML', `<br><div data-signature="1">${signatureHtml}</div>`)
    scheduleAutosave()
  }

  // Print the composed message body via a hidden iframe (Electron's
  // window.print would print the whole app window instead).
  const printMessage = (): void => {
    const title = (subjectRef.current || t('composer.newMessage'))
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
    const frame = document.createElement('iframe')
    frame.style.cssText = 'position:fixed;right:0;bottom:0;width:0;height:0;border:0'
    document.body.appendChild(frame)
    const doc = frame.contentWindow?.document
    if (!doc) {
      frame.remove()
      return
    }
    doc.open()
    doc.write(`<!doctype html><html><head><title>${title}</title></head><body>${bodyRef.current?.innerHTML ?? ''}</body></html>`)
    doc.close()
    frame.contentWindow?.focus()
    frame.contentWindow?.print()
    setTimeout(() => frame.remove(), 1000)
  }

  const toggleFullScreen = (): void => {
    setMaximized((m) => !m)
    setMinimized(false)
  }

  // Window container geometry per chrome state. Inline replies are a block in
  // the reader's flow instead, so they take no positioning at all.
  const containerCls = inline
    ? 'relative w-full rounded-lg border border-[var(--hairline-strong)]'
    : maximized
    ? 'left-1/2 top-1/2 h-[85vh] max-h-[860px] w-[750px] max-w-[calc(100%_-_96px)] -translate-x-1/2 -translate-y-1/2 rounded-xl'
    : minimized
      ? 'right-[60px] bottom-0 w-[320px] rounded-t-xl'
      : 'right-[60px] bottom-0 h-[600px] max-h-[calc(100%_-_20px)] w-[560px] max-w-[calc(100%_-_40px)] rounded-t-xl'

  return (
    <div
      onDragEnter={onDragEnter}
      onDragOver={onDragEnter}
      onDragLeave={onDragLeave}
      onDrop={onDrop}
      className={`compose-in flex flex-col overflow-hidden bg-[var(--surface)] ${
        inline ? '' : 'fixed z-[60] shadow-[0_8px_24px_rgba(0,0,0,.28)]'
      } ${containerCls} ${dragging ? 'outline outline-2 outline-offset-[-2px] outline-[var(--accent)]' : ''}`}
    >
      {dragging && (
        <div className="pointer-events-none absolute inset-0 z-[70] flex items-center justify-center bg-[var(--surface)]/85 text-sm font-medium text-[var(--text-1)]">
          {t('composer.dropFiles')}
        </div>
      )}
      {/* Header bar */}
      <div className="flex flex-none items-center gap-1 rounded-t-xl bg-[var(--surface-raised)] px-4 py-2.5">
        <button
          type="button"
          onClick={() => minimized && setMinimized(false)}
          className={`flex-1 truncate text-left text-sm font-medium text-[var(--text-1)] ${minimized ? 'cursor-pointer' : 'cursor-default'}`}
        >
          {seed?.subject || t('composer.newMessage')}
        </button>
        {!inline && (
          <>
            <button
              type="button"
              onClick={() => {
                setMinimized((m) => !m)
                setMaximized(false)
              }}
              title={t('composer.minimize')}
              aria-label={t('composer.minimize')}
              className={HEAD_BTN}
            >
              <Dash size={16} />
            </button>
            <button
              type="button"
              onClick={() => {
                setMaximized((m) => !m)
                setMinimized(false)
              }}
              title={maximized ? t('composer.exitFullScreen') : t('composer.fullScreen')}
              aria-label={maximized ? t('composer.exitFullScreen') : t('composer.fullScreen')}
              className={HEAD_BTN}
            >
              <Expand size={15} />
            </button>
          </>
        )}
        <button
          type="button"
          onClick={onClose}
          title={t('composer.close')}
          aria-label={t('composer.close')}
          className={HEAD_BTN}
        >
          <Close size={16} />
        </button>
      </div>

      {!minimized && (
        <>
          {/* Recipients + subject + body */}
          <div className="flex min-h-0 flex-1 flex-col overflow-hidden px-4">
            {pickable.length > 1 && (
              <div className="flex items-center gap-2 border-b border-[var(--hairline)] py-[9px]">
                <span className="w-8 text-[13px] text-[var(--text-2)]">{t('composer.from')}</span>
                <select
                  value={from}
                  onChange={(e) => changeFrom(e.target.value)}
                  title={t('composer.fromAddress')}
                  aria-label={t('composer.fromAddress')}
                  className="min-w-0 flex-1 cursor-pointer border-none bg-transparent text-sm text-[var(--text-1)] outline-none"
                >
                  {pickable.map((a) => (
                    <option key={a.email} value={a.email}>
                      {formatAddress({ name: a.displayName, email: a.email })}
                    </option>
                  ))}
                </select>
              </div>
            )}
            <div className="flex items-center gap-2 border-b border-[var(--hairline)] py-[9px]">
              <span className="w-8 text-[13px] text-[var(--text-2)]">{t('composer.to')}</span>
              <RecipientField
                accountId={accountId}
                placeholder={t('composer.recipients')}
                value={to}
                onChange={(v) => {
                  setTo(v)
                  scheduleAutosave()
                }}
              />
              <div className="flex flex-none items-center gap-1 pl-2 text-[13px] text-[var(--text-2)]">
                {!showCc && (
                  <button
                    type="button"
                    onClick={() => setShowCc(true)}
                    className="rounded px-1 hover:text-[var(--text-1)]"
                  >
                    {t('composer.cc')}
                  </button>
                )}
                {!showBcc && (
                  <button
                    type="button"
                    onClick={() => setShowBcc(true)}
                    className="rounded px-1 hover:text-[var(--text-1)]"
                  >
                    {t('composer.bcc')}
                  </button>
                )}
                <button
                  type="button"
                  onClick={revealRecipients}
                  title={t('composer.addRecipients')}
                  aria-label={t('composer.addRecipients')}
                  className="flex h-7 w-7 items-center justify-center rounded-full hover:bg-[var(--hover)]"
                >
                  <PersonAdd size={18} />
                </button>
              </div>
            </div>
            {showCc && (
              <div className="fade-in-fast flex items-center gap-2 border-b border-[var(--hairline)] py-[9px]">
                <span className="w-8 text-[13px] text-[var(--text-2)]">{t('composer.cc')}</span>
                <RecipientField
                  accountId={accountId}
                  placeholder={t('composer.carbonCopy')}
                  value={cc}
                  onChange={(v) => {
                    setCc(v)
                    scheduleAutosave()
                  }}
                />
              </div>
            )}
            {showBcc && (
              <div className="fade-in-fast flex items-center gap-2 border-b border-[var(--hairline)] py-[9px]">
                <span className="w-8 text-[13px] text-[var(--text-2)]">{t('composer.bcc')}</span>
                <RecipientField
                  accountId={accountId}
                  placeholder={t('composer.blindCarbonCopy')}
                  value={bcc}
                  onChange={(v) => {
                    setBcc(v)
                    scheduleAutosave()
                  }}
                />
              </div>
            )}
            <div className="flex items-center gap-2 border-b border-[var(--hairline)] py-[9px]">
              <input
                className="flex-1 border-none bg-transparent text-sm text-[var(--text-1)] outline-none"
                placeholder={t('composer.subject')}
                value={subject}
                onChange={(e) => {
                  setSubject(e.target.value)
                  scheduleAutosave()
                }}
              />
            </div>
            {sizeError && (
              <div className="fade-in-fast flex flex-none items-center gap-2 border-b border-[var(--hairline)] py-2 text-[13px] text-[var(--danger)]">
                <span className="min-w-0 flex-1">{sizeError}</span>
                <button
                  type="button"
                  onClick={() => setSizeError(null)}
                  title={t('composer.close')}
                  aria-label={t('composer.close')}
                  className="flex-none rounded px-1 hover:bg-[var(--hover)]"
                >
                  <Close size={14} />
                </button>
              </div>
            )}
            {attachments.length > 0 && (
              <div className="fade-in-fast flex flex-none items-center gap-2 border-b border-[var(--hairline)] py-2 text-[13px] text-[var(--text-2)]">
                <span className="flex min-w-0 items-center gap-1.5 truncate">
                  <Attach size={15} className="flex-none" />
                  {attachments.map((a) => a.filename).join(', ')}
                </span>
                <button
                  onClick={() => {
                    setAttachments([])
                    scheduleAutosave()
                  }}
                  className="shrink-0 rounded px-1 text-[var(--text-2)] hover:bg-[var(--hover)]"
                >
                  {t('composer.clear')}
                </button>
              </div>
            )}
            <div
              ref={bodyRef}
              contentEditable
              spellCheck={spellcheck}
              onInput={scheduleAutosave}
              onPaste={onPasteBody}
              // Delegated: chips come and go, and they live in DOM the editor
              // owns rather than React, so there is no per-chip handler to bind.
              onClick={(e) => {
                const chip = chipToRemove(e.target)
                if (!chip) return
                chip.remove()
                scheduleAutosave()
              }}
              className={`compose-body overflow-auto py-3.5 text-sm leading-[1.6] text-[var(--text-1)] outline-none ${
                inline ? 'min-h-[160px]' : 'min-h-0 flex-1'
              }`}
            />
          </div>

          {/* Formatting row (toggled by the Aa button; hidden in plain-text mode) */}
          {showFormatting && !plainText && (
            <div className="fade-in-fast flex flex-none items-center gap-0.5 overflow-x-auto border-t border-[var(--hairline)] px-3 py-1.5">
              {(
                [
                  ['bold', Bold, 'rtt.bold'],
                  ['italic', Italic, 'rtt.italic'],
                  ['underline', Underline, 'rtt.underline'],
                  ['strikeThrough', Strikethrough, 'rtt.strikethrough'],
                ] as const
              ).map(([cmd, Ico, key]) => (
                <button
                  key={cmd}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => format(cmd)}
                  title={t(key)}
                  aria-label={t(key)}
                  className={FMT_BTN}
                >
                  <Ico size={17} />
                </button>
              ))}
              <span className="mx-1 h-5 w-px flex-none bg-[var(--hairline-strong)]" />
              {(
                [
                  ['insertUnorderedList', ListBullet, 'rtt.bulletedList'],
                  ['insertOrderedList', ListNumber, 'rtt.numberedList'],
                  ['justifyLeft', AlignLeft, 'rtt.alignLeft'],
                  ['justifyCenter', AlignCenter, 'rtt.alignCenter'],
                  ['justifyRight', AlignRight, 'rtt.alignRight'],
                  ['outdent', Outdent, 'rtt.decreaseIndent'],
                  ['indent', Indent, 'rtt.increaseIndent'],
                ] as const
              ).map(([cmd, Ico, key]) => (
                <button
                  key={cmd}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => format(cmd)}
                  title={t(key)}
                  aria-label={t(key)}
                  className={FMT_BTN}
                >
                  <Ico size={17} />
                </button>
              ))}
              <span className="mx-1 h-5 w-px flex-none bg-[var(--hairline-strong)]" />
              <button
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => format('formatBlock', 'blockquote')}
                title={t('rtt.blockquote')}
                aria-label={t('rtt.blockquote')}
                className={FMT_BTN}
              >
                <Quote size={17} />
              </button>
              <button
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => format('removeFormat')}
                title={t('rtt.removeFormatting')}
                aria-label={t('rtt.removeFormatting')}
                className={FMT_BTN}
              >
                <RemoveFormat size={17} />
              </button>
            </div>
          )}

          {/* Bottom action bar */}
          <div className="flex flex-none items-center gap-0.5 px-2 py-2.5">
            {/* Split send button */}
            <div className="relative mr-1.5 flex flex-none">
              <div className="flex items-stretch overflow-hidden rounded-[18px] bg-[var(--accent)] text-white">
                <button
                  onClick={send}
                  className="px-5 py-2 text-sm font-medium hover:bg-[#1a6ae0]"
                >
                  {t('composer.send')}
                </button>
                <span className="w-px bg-white/30" />
                <button
                  type="button"
                  onClick={() => setSendMenuOpen((o) => !o)}
                  title={t('composer.moreSendOptions')}
                  aria-label={t('composer.moreSendOptions')}
                  className="flex items-center px-1.5 hover:bg-[#1a6ae0]"
                >
                  <ChevronDown size={16} />
                </button>
              </div>
              {sendMenuOpen && (
                <>
                  <div className="fixed inset-0 z-40" onClick={() => setSendMenuOpen(false)} />
                  <div className="menu-in absolute bottom-full left-0 z-50 mb-2 min-w-[180px] rounded-lg border border-[var(--hairline-strong)] bg-[var(--surface)] py-1 shadow-[0_2px_10px_rgba(0,0,0,.2)]">
                    <button
                      type="button"
                      onClick={() => {
                        setSendMenuOpen(false)
                        send()
                      }}
                      className="flex w-full items-center px-4 py-2 text-left text-sm text-[var(--text-1)] hover:bg-[var(--hover)]"
                    >
                      {t('composer.sendNow')}
                    </button>
                  </div>
                </>
              )}
            </div>

            {/* Formatting toggle (hidden in plain-text mode) */}
            {!plainText && (
              <button
                type="button"
                onClick={() => setShowFormatting((s) => !s)}
                title={t('rtt.formatting')}
                aria-label={t('rtt.formatting')}
                className={`${TOOL_BTN} ${showFormatting ? 'bg-[var(--hover)] text-[var(--text-1)]' : ''}`}
              >
                <span className="text-[15px] font-medium leading-none">Aa</span>
              </button>
            )}

            {/* Attach */}
            <button
              type="button"
              onClick={() => fileInputRef.current?.click()}
              title={t('composer.attach')}
              aria-label={t('composer.attach')}
              className={TOOL_BTN}
            >
              <Attach size={19} />
            </button>
            <input
              ref={fileInputRef}
              type="file"
              multiple
              className="hidden"
              onChange={(e) => void addFiles(e.target.files)}
            />

            {/* Link */}
            <div className="relative flex flex-none">
              <button
                type="button"
                onMouseDown={(e) => e.preventDefault()}
                onClick={openLinkDialog}
                title={t('composer.insertLink')}
                aria-label={t('composer.insertLink')}
                className={`${TOOL_BTN} ${linkOpen ? 'bg-[var(--hover)] text-[var(--text-1)]' : ''}`}
              >
                <Link size={19} />
              </button>
              <LinkPopover
                open={linkOpen}
                text={linkText}
                url={linkUrl}
                error={linkError}
                onText={setLinkText}
                onUrl={setLinkUrl}
                onApply={applyLink}
                onClose={() => setLinkOpen(false)}
              />
            </div>

            {/* Emoji */}
            <div className="relative flex flex-none">
              <button
                type="button"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => setEmojiOpen((o) => !o)}
                title={t('composer.insertEmoji')}
                aria-label={t('composer.insertEmoji')}
                className={TOOL_BTN}
              >
                <Emoji size={19} />
              </button>
              {emojiOpen && (
                <>
                  <div className="fixed inset-0 z-40" onClick={() => setEmojiOpen(false)} />
                  <div className="menu-in absolute bottom-full left-0 z-50 mb-2 grid w-[220px] grid-cols-5 gap-1 rounded-lg border border-[var(--hairline-strong)] bg-[var(--surface)] p-2 shadow-[0_2px_10px_rgba(0,0,0,.2)]">
                    {EMOJI.map((e) => (
                      <button
                        key={e}
                        type="button"
                        onMouseDown={(ev) => ev.preventDefault()}
                        onClick={() => insertEmoji(e)}
                        className="flex h-8 w-8 items-center justify-center rounded text-lg hover:bg-[var(--hover)]"
                      >
                        {e}
                      </button>
                    ))}
                  </div>
                </>
              )}
            </div>

            {/* Insert from Drive */}
            <div className="relative flex flex-none">
              <button
                type="button"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => {
                  // Capture before the picker renders: its search field
                  // autofocuses and collapses the body selection.
                  if (!driveOpen) body.captureRange()
                  setDriveOpen((o) => !o)
                }}
                title={t('composer.insertFromDrive')}
                aria-label={t('composer.insertFromDrive')}
                className={`${TOOL_BTN} ${driveOpen ? 'bg-[var(--hover)] text-[var(--text-1)]' : ''}`}
              >
                <Drive size={19} />
              </button>
              <DrivePicker
                open={driveOpen}
                accountId={accountId}
                onInsert={(file) => {
                  const html = driveChipHtml(file, t)
                  if (html) {
                    body.insertHtml(`${html}&nbsp;`)
                    scheduleAutosave()
                  }
                  setDriveOpen(false)
                }}
                onClose={() => setDriveOpen(false)}
              />
            </div>

            {/* Insert photo */}
            <div className="relative flex flex-none">
              <button
                type="button"
                onMouseDown={(e) => e.preventDefault()}
                onClick={openImageDialog}
                title={t('composer.insertPhoto')}
                aria-label={t('composer.insertPhoto')}
                className={`${TOOL_BTN} ${imageOpen ? 'bg-[var(--hover)] text-[var(--text-1)]' : ''}`}
              >
                <Image size={19} />
              </button>
              <ImagePopover
                open={imageOpen}
                url={imageUrl}
                error={imageError}
                onUrl={setImageUrl}
                onApply={applyImage}
                onClose={() => setImageOpen(false)}
              />
            </div>

            {/* Insert signature */}
            <button
              type="button"
              onMouseDown={(e) => e.preventDefault()}
              onClick={insertSignature}
              disabled={!signatureHtml}
              title={t('composer.insertSignature')}
              aria-label={t('composer.insertSignature')}
              className={`${TOOL_BTN} disabled:opacity-40`}
            >
              <Pen size={18} />
            </button>

            {/* Select layout (new-feature dot kept: still new) */}
            <div className="flex flex-none">
              <button
                type="button"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => setLayoutOpen((o) => !o)}
                title={t('composer.selectLayout')}
                aria-label={t('composer.selectLayout')}
                className={`${TOOL_BTN} relative ${layoutOpen ? 'bg-[var(--hover)] text-[var(--text-1)]' : ''}`}
              >
                <Layout size={19} />
                <span className="absolute right-1.5 top-1.5 h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
              </button>
              <LayoutPicker
                open={layoutOpen}
                templates={templates}
                onApply={(html) => {
                  const current = bodyRef.current?.innerHTML ?? ''
                  // applyTemplate keeps only the marked signature, so anything
                  // else — a reply's quoted thread, an inserted Drive chip, a
                  // slot list — is about to be replaced. Confirm when there is
                  // something to lose; an effectively empty body is the common
                  // path and must not prompt.
                  if (
                    hasContentBeyondSignature(current) &&
                    !window.confirm(t('layout.applyConfirm'))
                  ) {
                    setLayoutOpen(false)
                    return
                  }
                  // Via execCommand rather than assigning innerHTML, so the
                  // replacement joins the contentEditable undo stack and
                  // Ctrl+Z can recover the old body.
                  body.replaceAllHtml(applyTemplate(current, html))
                  setLayoutOpen(false)
                  scheduleAutosave()
                }}
                onSaveCurrent={(name) => {
                  // Strip the signature before storing: a template that bakes
                  // one in gets the live signature appended after it on every
                  // apply (two sign-offs), and its own marker then shadows the
                  // live one for later applies.
                  const html = stripSignatureBlock(bodyRef.current?.innerHTML ?? '')
                  void api
                    .createTemplate(name, html)
                    .then((row) => setTemplates((ts) => [row, ...ts]))
                }}
                onRename={(id, name) => {
                  setTemplates((ts) => ts.map((tpl) => (tpl.id === id ? { ...tpl, name } : tpl)))
                  void api.renameTemplate(id, name)
                }}
                onDelete={(id) => {
                  setTemplates((ts) => ts.filter((tpl) => tpl.id !== id))
                  void api.deleteTemplate(id)
                }}
                onClose={() => setLayoutOpen(false)}
              />
            </div>

            {/* Propose times */}
            <div className="relative flex flex-none">
              <button
                type="button"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => {
                  // Capture before the picker renders: ticking a slot
                  // checkbox moves focus out of the body.
                  if (!slotsOpen) body.captureRange()
                  setSlotsOpen((o) => !o)
                }}
                title={t('composer.proposeTimes')}
                aria-label={t('composer.proposeTimes')}
                className={`${TOOL_BTN} ${slotsOpen ? 'bg-[var(--hover)] text-[var(--text-1)]' : ''}`}
              >
                <CalendarAdd size={19} />
              </button>
              <TimeSlotPicker
                open={slotsOpen}
                accountId={accountId}
                onInsert={(slots) => {
                  const title = subjectRef.current || t('composer.newMessage')
                  const items = slots
                    .map((s) => {
                      const label = new Date(s.start).toLocaleString(undefined, {
                        weekday: 'long',
                        day: 'numeric',
                        month: 'long',
                        hour: '2-digit',
                        minute: '2-digit',
                      })
                      const href = templateEventUrl({ title, start: s.start, end: s.end })
                      return `<li><a href="${escapeAttr(href)}" target="_blank" rel="noopener noreferrer">${escapeHtml(label)}</a></li>`
                    })
                    .join('')
                  body.insertHtml(`<p>${escapeHtml(t('slots.intro'))}</p><ul>${items}</ul>`)
                  setSlotsOpen(false)
                  scheduleAutosave()
                }}
                onClose={() => setSlotsOpen(false)}
              />
            </div>

            {/* More options */}
            <div className="relative flex flex-none">
              <button
                type="button"
                onClick={() => {
                  setMoreOpen((o) => !o)
                  setLabelMenuOpen(false)
                }}
                title={t('composer.moreOptions')}
                aria-label={t('composer.moreOptions')}
                className={`${TOOL_BTN} ${moreOpen ? 'bg-[var(--hover)] text-[var(--text-1)]' : ''}`}
              >
                <DotsVertical size={19} />
              </button>
              {moreOpen && (
                <>
                  <div
                    className="fixed inset-0 z-40"
                    onClick={() => {
                      setMoreOpen(false)
                      setLabelMenuOpen(false)
                    }}
                  />
                  <div className="menu-in absolute bottom-full right-0 z-50 mb-2 min-w-[240px] rounded-lg border border-[var(--hairline-strong)] bg-[var(--surface)] py-1.5 text-sm text-[var(--text-1)] shadow-[0_2px_10px_rgba(0,0,0,.2)]">
                    <button
                      type="button"
                      onClick={() => {
                        setMoreOpen(false)
                        toggleFullScreen()
                      }}
                      className="flex w-full items-center gap-3 px-4 py-2 text-left hover:bg-[var(--hover)]"
                    >
                      <Expand size={17} className="flex-none text-[var(--text-2)]" />
                      <span className="flex-1">{t('composer.fullScreenDefault')}</span>
                      {maximized && <Check size={16} className="flex-none text-[var(--accent)]" />}
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setPlainText((p) => !p)
                        setMoreOpen(false)
                      }}
                      className="flex w-full items-center gap-3 px-4 py-2 text-left hover:bg-[var(--hover)]"
                    >
                      <PlainText size={17} className="flex-none text-[var(--text-2)]" />
                      <span className="flex-1">{t('composer.plainTextMode')}</span>
                      {plainText && <Check size={16} className="flex-none text-[var(--accent)]" />}
                    </button>
                    <div className="my-1.5 h-px bg-[var(--hairline)]" />
                    <button
                      type="button"
                      onClick={() => {
                        setMoreOpen(false)
                        printMessage()
                      }}
                      className="flex w-full items-center gap-3 px-4 py-2 text-left hover:bg-[var(--hover)]"
                    >
                      <Print size={17} className="flex-none text-[var(--text-2)]" />
                      <span className="flex-1">{t('composer.print')}</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setSpellcheck((s) => !s)
                        setMoreOpen(false)
                      }}
                      className="flex w-full items-center gap-3 px-4 py-2 text-left hover:bg-[var(--hover)]"
                    >
                      <SpellCheck size={17} className="flex-none text-[var(--text-2)]" />
                      <span className="flex-1">{t('composer.spellCheck')}</span>
                      {spellcheck && <Check size={16} className="flex-none text-[var(--accent)]" />}
                    </button>
                    <div className="my-1.5 h-px bg-[var(--hairline)]" />
                    <button
                      type="button"
                      onClick={() => setLabelMenuOpen((o) => !o)}
                      title={t('composer.labels')}
                      aria-label={t('composer.labels')}
                      aria-expanded={labelMenuOpen}
                      className="flex w-full items-center gap-3 px-4 py-2 text-left hover:bg-[var(--hover)]"
                    >
                      <Tag size={17} className="flex-none text-[var(--text-2)]" />
                      <span className="flex-1">{t('composer.labels')}</span>
                      {labelIds.length > 0 && (
                        <span className="flex-none text-xs text-[var(--text-3)]">{labelIds.length}</span>
                      )}
                      {/* Points down when expanded: the list opens in place
                          below this row, not as a flyout beside the menu. */}
                      {labelMenuOpen ? (
                        <ChevronDown size={16} className="flex-none text-[var(--text-2)]" />
                      ) : (
                        <ChevronRight size={16} className="flex-none text-[var(--text-2)]" />
                      )}
                    </button>
                    <LabelMenu
                      open={labelMenuOpen}
                      labels={labels}
                      selected={labelIds}
                      onToggle={(id) => {
                        setLabelIds((cur) => (cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id]))
                        scheduleAutosave()
                      }}
                    />
                  </div>
                </>
              )}
            </div>

            {/* Discard */}
            <button
              type="button"
              onClick={discard}
              title={t('composer.discard')}
              aria-label={t('composer.discard')}
              className={`${TOOL_BTN} ml-auto`}
            >
              <Trash size={19} />
            </button>
          </div>
        </>
      )}
    </div>
  )
}
