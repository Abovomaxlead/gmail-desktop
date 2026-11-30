/**
 * WYSIWYG contentEditable editor for a Gmail send-as signature, paired with
 * RichTextToolbar. Sanitizes HTML on load and tracks a character count
 * against Gmail's signature size limit.
 */

import { useEffect, useRef, useState, type CSSProperties } from 'react'
import { stripActiveMarkup } from '../../../../shared/html'
import { useT } from '../../i18n'
import { RichTextToolbar } from '../RichTextToolbar'

// document.execCommand is deprecated but remains the pragmatic, dependency-free
// way to drive a contentEditable toolbar in Electron/Chromium (same choice the
// Composer body makes).
function exec(command: string, value?: string): void {
  document.execCommand(command, false, value)
}

// execCommand names whose on/off state the toolbar reflects as the caret moves.
const ACTIVE_COMMANDS = [
  'bold',
  'italic',
  'underline',
  'strikeThrough',
  'insertUnorderedList',
  'insertOrderedList',
  'justifyLeft',
  'justifyCenter',
  'justifyRight',
] as const

// Gmail rejects send-as signatures beyond ~10,000 characters of HTML.
const GMAIL_SIGNATURE_LIMIT = 10_000

const editableStyle: CSSProperties = {
  minHeight: 96,
  maxHeight: 260,
  overflowY: 'auto',
  padding: '10px 12px',
  fontSize: 14,
  lineHeight: 1.6,
  color: 'var(--text-1)',
  outline: 'none',
}

/**
 * WYSIWYG editor for a Gmail send-as signature. Follows the Composer body's
 * contentEditable idiom: the editable HTML is injected imperatively (on mount
 * and whenever `value` changes from OUTSIDE — save result, account switch),
 * never on our own keystrokes, so React can't clobber the caret mid-typing.
 * Every edit is sanitized on load; the caller sanitizes again on save.
 */
export function SignatureEditor({
  value,
  onChange,
  ariaLabel,
}: {
  value: string
  onChange: (html: string) => void
  ariaLabel?: string
}) {
  const t = useT()
  const effectiveAriaLabel = ariaLabel ?? t('signature.label')
  const editorRef = useRef<HTMLDivElement>(null)
  // The HTML currently reflected in the DOM. Lets the value-effect distinguish
  // an outside change (re-inject) from an echo of our own onInput (skip).
  const lastHtmlRef = useRef<string | null>(null)
  const [focused, setFocused] = useState(false)
  const [act, setAct] = useState<Record<string, boolean>>({})
  const [count, setCount] = useState(0)

  const syncEmpty = () => {
    const el = editorRef.current
    if (!el) return
    // contentEditable keeps a stray <br> after you delete everything, so :empty
    // is unreliable — drive the placeholder off textContent instead.
    const empty = (el.textContent ?? '').trim() === '' && !el.querySelector('img,hr,table')
    el.classList.toggle('is-empty', empty)
  }

  useEffect(() => {
    const el = editorRef.current
    if (!el) return
    if (value === lastHtmlRef.current) return
    const clean = stripActiveMarkup(value)
    el.innerHTML = clean
    lastHtmlRef.current = value
    setCount(clean.length)
    syncEmpty()
  }, [value])

  const handleInput = () => {
    const el = editorRef.current
    if (!el) return
    const html = el.innerHTML
    lastHtmlRef.current = html
    setCount(html.length)
    syncEmpty()
    onChange(html)
  }

  const refreshActive = () => {
    if (document.activeElement !== editorRef.current) return
    try {
      const next: Record<string, boolean> = {}
      for (const cmd of ACTIVE_COMMANDS) next[cmd] = document.queryCommandState(cmd)
      setAct(next)
    } catch {
      // queryCommandState can throw when there's no live selection.
    }
  }

  // Highlight the active inline styles as the caret/selection moves.
  useEffect(() => {
    document.addEventListener('selectionchange', refreshActive)
    return () => document.removeEventListener('selectionchange', refreshActive)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const run = (command: string, arg?: string) => {
    editorRef.current?.focus()
    exec(command, arg)
    handleInput()
    refreshActive()
  }

  const focusEditor = () => editorRef.current?.focus()

  const clearFormatting = () => {
    editorRef.current?.focus()
    exec('removeFormat')
    exec('unlink')
    handleInput()
    refreshActive()
  }

  const overLimit = count > GMAIL_SIGNATURE_LIMIT

  return (
    <div>
      <div
        style={{
          border: `1px solid ${focused ? 'var(--accent)' : 'var(--hairline-strong)'}`,
          borderRadius: 8,
          background: 'var(--surface)',
          overflow: 'hidden',
          boxShadow: focused ? '0 0 0 1px var(--accent)' : 'none',
        }}
      >
        <RichTextToolbar run={run} focusEditor={focusEditor} active={act} onClearFormatting={clearFormatting} />
        <div
          ref={editorRef}
          className="signature-editable"
          contentEditable
          role="textbox"
          aria-multiline="true"
          aria-label={effectiveAriaLabel}
          onInput={handleInput}
          onFocus={() => setFocused(true)}
          onBlur={() => setFocused(false)}
          style={editableStyle}
        />
      </div>
      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          gap: 12,
          marginTop: 6,
          fontSize: 12,
          color: overLimit ? '#e37400' : 'var(--text-3)',
        }}
      >
        <span aria-live="polite">{overLimit ? t('signature.tooLarge') : ''}</span>
        <span>{t('signature.characters', { count: count.toLocaleString() })}</span>
      </div>
    </div>
  )
}
