/**
 * Reusable execCommand-driven rich-text formatting toolbar for a
 * contentEditable surface (used by the signature editor). Provides bold/
 * italic/underline/strikethrough, font size, text/highlight color pickers,
 * lists, alignment, indent, blockquote, link/image insertion, and clear
 * formatting; the host owns the editable element and passes in `run`/
 * `focusEditor`/`active`/`onClearFormatting`.
 */

import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import { validateSignatureUrl } from '../lib/signatureLink'
import { useT } from '../i18n'
import {
  AlignCenter,
  AlignLeft,
  AlignRight,
  Bold,
  FontSize,
  Highlight,
  Image as ImageIcon,
  Indent,
  Italic,
  Link as LinkIcon,
  ListBullet,
  ListNumber,
  Outdent,
  Quote,
  RemoveFormat,
  Strikethrough,
  TextColor,
  Underline,
} from './icons'

// Eight-swatch palette shared by both color popovers: the app's design label
// hexes (docs/design/Gmail.dc.html LABELS) bookended by black and white.
const SWATCHES = ['#000000', '#0b57d0', '#1a73e8', '#188038', '#12a4af', '#8430ce', '#e37400', '#ffffff']

// Downscales a picked image to `maxWidth` px wide (keeps signature payloads
// sane) and returns a data: URI. Small images pass through untouched. PNGs keep
// their alpha; everything else is re-encoded as JPEG.
async function fileToDataUri(file: File, maxWidth = 300): Promise<string> {
  const source = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(reader.result as string)
    reader.onerror = () => reject(reader.error ?? new Error('read failed'))
    reader.readAsDataURL(file)
  })
  const img = await new Promise<HTMLImageElement>((resolve, reject) => {
    const el = new window.Image()
    el.onload = () => resolve(el)
    el.onerror = () => reject(new Error('decode failed'))
    el.src = source
  })
  if (!img.width || img.width <= maxWidth) return source
  const scale = maxWidth / img.width
  const canvas = document.createElement('canvas')
  canvas.width = maxWidth
  canvas.height = Math.max(1, Math.round(img.height * scale))
  const ctx = canvas.getContext('2d')
  if (!ctx) return source
  ctx.drawImage(img, 0, 0, canvas.width, canvas.height)
  const type = file.type === 'image/png' ? 'image/png' : 'image/jpeg'
  return canvas.toDataURL(type, 0.9)
}

const toolbarStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  flexWrap: 'wrap',
  gap: 2,
  padding: '5px 6px',
  borderBottom: '1px solid var(--hairline)',
}

function toolBtnStyle(active: boolean): CSSProperties {
  return {
    display: 'flex',
    alignItems: 'center',
    justifyContent: 'center',
    width: 30,
    height: 30,
    borderRadius: 6,
    border: 'none',
    cursor: 'pointer',
    color: active ? 'var(--accent)' : 'var(--text-2)',
    background: active ? 'var(--accent-soft)' : 'transparent',
  }
}

function ToolButton({
  onActivate,
  active = false,
  title,
  children,
}: {
  onActivate: () => void
  active?: boolean
  title: string
  children: ReactNode
}) {
  return (
    <button
      type="button"
      // Keep the current selection in the editable when the button is pressed
      // (mousedown would otherwise move focus and collapse the range).
      onMouseDown={(e) => e.preventDefault()}
      onClick={onActivate}
      title={title}
      aria-label={title}
      aria-pressed={active}
      style={toolBtnStyle(active)}
      onMouseEnter={(e) => {
        if (!active) e.currentTarget.style.background = 'var(--hover)'
      }}
      onMouseLeave={(e) => {
        if (!active) e.currentTarget.style.background = 'transparent'
      }}
    >
      {children}
    </button>
  )
}

function Divider() {
  return <span aria-hidden style={{ width: 1, alignSelf: 'stretch', margin: '3px 4px', background: 'var(--hairline)' }} />
}

// A toolbar button that opens an 8-swatch palette popover, then applies `command`
// (foreColor / hiliteColor) with the chosen hex.
function ColorButton({
  title,
  command,
  run,
  icon,
}: {
  title: string
  command: string
  run: (command: string, value?: string) => void
  icon: ReactNode
}) {
  const [open, setOpen] = useState(false)
  const ref = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!open) return
    const onDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false)
    }
    document.addEventListener('mousedown', onDown)
    return () => document.removeEventListener('mousedown', onDown)
  }, [open])

  return (
    <div ref={ref} style={{ position: 'relative', display: 'flex' }}>
      <button
        type="button"
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => setOpen((o) => !o)}
        title={title}
        aria-label={title}
        aria-haspopup="true"
        aria-expanded={open}
        style={toolBtnStyle(open)}
        onMouseEnter={(e) => {
          if (!open) e.currentTarget.style.background = 'var(--hover)'
        }}
        onMouseLeave={(e) => {
          if (!open) e.currentTarget.style.background = 'transparent'
        }}
      >
        {icon}
      </button>
      {open && (
        <div
          role="menu"
          style={{
            position: 'absolute',
            top: '100%',
            left: 0,
            zIndex: 30,
            marginTop: 4,
            display: 'grid',
            gridTemplateColumns: 'repeat(4, 20px)',
            gap: 5,
            padding: 8,
            borderRadius: 8,
            border: '1px solid var(--hairline-strong)',
            background: 'var(--surface)',
            boxShadow: '0 4px 14px rgba(0,0,0,0.18)',
          }}
        >
          {SWATCHES.map((hex) => (
            <button
              key={hex}
              type="button"
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                run(command, hex)
                setOpen(false)
              }}
              title={hex}
              aria-label={hex}
              style={{
                width: 20,
                height: 20,
                borderRadius: 4,
                cursor: 'pointer',
                background: hex,
                border: '1px solid var(--hairline-strong)',
              }}
            />
          ))}
        </div>
      )}
    </div>
  )
}

export interface RichTextToolbarProps {
  /** Runs an execCommand against the editable and refreshes state. */
  run: (command: string, value?: string) => void
  /** Focuses the editable (used before prompts/dialogs so the selection survives). */
  focusEditor: () => void
  /** Active-state lookup keyed by execCommand name. */
  active: Record<string, boolean>
  /** removeFormat + unlink in one step. */
  onClearFormatting: () => void
}

/**
 * Reusable execCommand-driven formatting toolbar for a contentEditable surface.
 * The host owns the editable and the imperative-innerHTML idiom; this component
 * only issues commands via `run`/`onClearFormatting` and reflects `active`.
 * Every control preventDefaults mousedown so the caret/selection survives clicks.
 */
export function RichTextToolbar({ run, focusEditor, active, onClearFormatting }: RichTextToolbarProps) {
  const t = useT()
  const fileRef = useRef<HTMLInputElement>(null)

  const insertLink = () => {
    focusEditor()
    const input = prompt(t('rtt.promptLinkUrl'))
    if (input == null) return
    const url = validateSignatureUrl(input)
    if (!url) {
      if (input.trim()) alert(t('rtt.invalidLinkUrl'))
      return
    }
    run('createLink', url)
  }

  const insertImageUrl = () => {
    focusEditor()
    const input = prompt(t('rtt.promptImageUrl'))
    if (input == null) return
    const url = validateSignatureUrl(input)
    if (!url || !url.startsWith('https://')) {
      if (input.trim()) alert(t('rtt.invalidImageUrl'))
      return
    }
    run('insertImage', url)
  }

  const onFilePicked = async (file: File | undefined) => {
    if (!file) return
    try {
      const dataUri = await fileToDataUri(file)
      focusEditor()
      run('insertImage', dataUri)
    } catch {
      alert(t('rtt.imageReadFailed'))
    }
  }

  return (
    <div style={toolbarStyle} role="toolbar" aria-label={t('rtt.formatting')}>
      {/* Text */}
      <ToolButton onActivate={() => run('bold')} active={active.bold} title={t('rtt.bold')}>
        <Bold size={16} />
      </ToolButton>
      <ToolButton onActivate={() => run('italic')} active={active.italic} title={t('rtt.italic')}>
        <Italic size={16} />
      </ToolButton>
      <ToolButton onActivate={() => run('underline')} active={active.underline} title={t('rtt.underline')}>
        <Underline size={16} />
      </ToolButton>
      <ToolButton onActivate={() => run('strikeThrough')} active={active.strikeThrough} title={t('rtt.strikethrough')}>
        <Strikethrough size={16} />
      </ToolButton>
      <label
        title={t('rtt.textSize')}
        style={{ display: 'flex', alignItems: 'center', gap: 4, height: 30, padding: '0 4px', color: 'var(--text-2)' }}
      >
        <FontSize size={16} />
        <select
          aria-label={t('rtt.textSize')}
          defaultValue="3"
          onChange={(e) => run('fontSize', e.target.value)}
          style={{
            height: 26,
            border: '1px solid var(--hairline-strong)',
            borderRadius: 6,
            background: 'var(--surface)',
            color: 'var(--text-1)',
            fontSize: 13,
            padding: '0 4px',
            cursor: 'pointer',
          }}
        >
          <option value="1">{t('rtt.sizeSmall')}</option>
          <option value="3">{t('rtt.sizeNormal')}</option>
          <option value="5">{t('rtt.sizeLarge')}</option>
          <option value="7">{t('rtt.sizeHuge')}</option>
        </select>
      </label>
      <ColorButton title={t('rtt.textColor')} command="foreColor" run={run} icon={<TextColor size={16} />} />
      <ColorButton title={t('rtt.highlightColor')} command="hiliteColor" run={run} icon={<Highlight size={16} />} />

      <Divider />

      {/* Paragraph */}
      <ToolButton onActivate={() => run('insertUnorderedList')} active={active.insertUnorderedList} title={t('rtt.bulletedList')}>
        <ListBullet size={16} />
      </ToolButton>
      <ToolButton onActivate={() => run('insertOrderedList')} active={active.insertOrderedList} title={t('rtt.numberedList')}>
        <ListNumber size={16} />
      </ToolButton>
      <ToolButton onActivate={() => run('justifyLeft')} active={active.justifyLeft} title={t('rtt.alignLeft')}>
        <AlignLeft size={16} />
      </ToolButton>
      <ToolButton onActivate={() => run('justifyCenter')} active={active.justifyCenter} title={t('rtt.alignCenter')}>
        <AlignCenter size={16} />
      </ToolButton>
      <ToolButton onActivate={() => run('justifyRight')} active={active.justifyRight} title={t('rtt.alignRight')}>
        <AlignRight size={16} />
      </ToolButton>
      <ToolButton onActivate={() => run('outdent')} title={t('rtt.decreaseIndent')}>
        <Outdent size={16} />
      </ToolButton>
      <ToolButton onActivate={() => run('indent')} title={t('rtt.increaseIndent')}>
        <Indent size={16} />
      </ToolButton>
      <ToolButton onActivate={() => run('formatBlock', 'blockquote')} title={t('rtt.blockquote')}>
        <Quote size={16} />
      </ToolButton>

      <Divider />

      {/* Insert */}
      <ToolButton onActivate={insertLink} title={t('rtt.insertLink')}>
        <LinkIcon size={16} />
      </ToolButton>
      <ToolButton onActivate={insertImageUrl} title={t('rtt.insertImageUrl')}>
        <ImageIcon size={16} />
      </ToolButton>
      <ToolButton onActivate={() => fileRef.current?.click()} title={t('rtt.insertImageFile')}>
        <ImageIcon size={16} strokeWidth={1.3} />
      </ToolButton>
      <input
        ref={fileRef}
        type="file"
        accept="image/*"
        style={{ display: 'none' }}
        onChange={(e) => {
          void onFilePicked(e.target.files?.[0])
          e.target.value = ''
        }}
      />

      <Divider />

      <ToolButton onActivate={onClearFormatting} title={t('rtt.removeFormatting')}>
        <RemoveFormat size={16} />
      </ToolButton>
    </div>
  )
}
