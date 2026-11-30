/**
 * Composer To/Cc input: a plain controlled text field augmented with a
 * debounced autocomplete dropdown that merges local contact-history
 * suggestions with directory-people search results, plus avatar rendering
 * and keyboard navigation for picking a suggestion.
 */

import { useEffect, useRef, useState } from 'react'
import type { ContactSuggestion, DirectoryPerson } from '../../../shared/types'
import { api } from '../api'
import { mergeSuggestions } from '../lib/mergeSuggestions'
import { hashColor } from '../lib/hashColor'

// Suggestion-row avatar: same hashColor-initials-circle pattern as
// ThreadReader's sender avatar, plus an async photo swap-in. Fixed-size
// circle either way, so nothing ever shifts layout; the initials render
// immediately and stay put until (if ever) the data: URL resolves — no
// broken-image flash, since an <img> is only mounted once its src is known
// good.
function Avatar({ accountId, suggestion }: { accountId: number; suggestion: ContactSuggestion }) {
  const [dataUrl, setDataUrl] = useState<string | null>(null)

  useEffect(() => {
    setDataUrl(null)
    const photoUrl = suggestion.photoUrl
    if (!photoUrl) return
    let cancelled = false
    void api.avatarGet(accountId, photoUrl).then((url) => {
      if (!cancelled) setDataUrl(url)
    })
    return () => {
      cancelled = true
    }
  }, [accountId, suggestion.photoUrl])

  const initial = (suggestion.name ?? suggestion.email).charAt(0).toUpperCase()

  return (
    <div
      className="flex size-8 shrink-0 items-center justify-center overflow-hidden rounded-full text-[13px] text-white"
      style={{ background: hashColor(suggestion.email) }}
    >
      {dataUrl ? <img src={dataUrl} alt="" className="size-full object-cover" /> : initial}
    </div>
  )
}

// Extracted To/Cc input. The controlled-input contract is preserved exactly:
// `value`/`onChange`/`placeholder` behave as the raw <input> they replace, so
// the Composer's autosave keeps firing identically on every change. Everything
// added here (suggestion dropdown) sits alongside that contract without
// changing its value semantics.
export function RecipientField({
  accountId,
  value,
  onChange,
  placeholder,
}: {
  accountId: number
  value: string
  onChange: (value: string) => void
  placeholder: string
}) {
  const [suggestions, setSuggestions] = useState<ContactSuggestion[]>([])
  const [open, setOpen] = useState(false)
  const [highlight, setHighlight] = useState(0)
  const containerRef = useRef<HTMLDivElement>(null)
  const inputRef = useRef<HTMLInputElement>(null)
  const debounceRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  // Latest-wins guard: only the newest in-flight request may apply results, so
  // a slow earlier keystroke can't overwrite a faster later one.
  const seqRef = useRef(0)

  // Text after the last comma is the token currently being edited.
  const activeToken = (): string => value.slice(value.lastIndexOf(',') + 1)

  useEffect(() => () => clearTimeout(debounceRef.current), [])

  useEffect(() => {
    if (!open) return
    const onDown = (e: MouseEvent): void => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        seqRef.current++ // discard any in-flight request when dropdown is dismissed
        setOpen(false)
      }
    }
    document.addEventListener('mousedown', onDown)
    return () => document.removeEventListener('mousedown', onDown)
  }, [open])

  const runQuery = (query: string): void => {
    clearTimeout(debounceRef.current)
    const trimmed = query.trim()
    if (trimmed.length < 2) {
      seqRef.current++ // discard any in-flight request when dropdown is dismissed
      setOpen(false)
      setSuggestions([])
      return
    }
    const seq = ++seqRef.current
    debounceRef.current = setTimeout(() => {
      // Two-phase, both guarded by seq (latest keystroke wins): local history
      // renders the moment it arrives — never held back by the directory's 3s
      // worst case — then the merged list replaces it when the directory
      // answers. mergeSuggestions only APPENDS below the local rows, so the
      // highlight index stays valid and is deliberately not reset in phase two.
      // The directory promise is caught to [] so no directory/IPC failure can
      // ever suppress local suggestions (main already degrades API errors).
      const localP = api.suggestContacts(accountId, trimmed)
      const directoryP = api.searchDirectory(accountId, trimmed).catch((): DirectoryPerson[] => [])
      void localP
        .then((rows) => {
          if (seq !== seqRef.current) return
          setSuggestions(rows)
          setHighlight(0)
          setOpen(rows.length > 0)
        })
        .catch(() => {})
      void Promise.all([localP, directoryP])
        .then(([rows, directory]) => {
          if (seq !== seqRef.current) return
          const merged = mergeSuggestions(rows, directory)
          setSuggestions(merged)
          setOpen(merged.length > 0)
        })
        .catch(() => {})
    }, 150)
  }

  const handleChange = (next: string): void => {
    onChange(next)
    runQuery(next.slice(next.lastIndexOf(',') + 1))
  }

  const insert = (c: ContactSuggestion): void => {
    const formatted = c.name ? `${c.name} <${c.email}>` : c.email
    const head = value.slice(0, value.lastIndexOf(',') + 1)
    const next = head ? `${head} ${formatted}, ` : `${formatted}, `
    onChange(next)
    setOpen(false)
    setSuggestions([])
    seqRef.current++ // discard any in-flight request for the token we just replaced
    inputRef.current?.focus()
  }

  const onKeyDown = (e: React.KeyboardEvent<HTMLInputElement>): void => {
    if (!open || suggestions.length === 0) return // closed: behave exactly like a plain input
    if (e.key === 'ArrowDown') {
      e.preventDefault()
      setHighlight((h) => (h + 1) % suggestions.length)
    } else if (e.key === 'ArrowUp') {
      e.preventDefault()
      setHighlight((h) => (h - 1 + suggestions.length) % suggestions.length)
    } else if (e.key === 'Enter' || e.key === 'Tab') {
      e.preventDefault()
      insert(suggestions[highlight])
    } else if (e.key === 'Escape') {
      e.preventDefault()
      seqRef.current++ // discard any in-flight request when dropdown is dismissed
      setOpen(false)
    }
  }

  return (
    <div ref={containerRef} className="relative flex-1">
      <input
        ref={inputRef}
        className="w-full border-none bg-transparent text-sm text-[var(--text-1)] outline-none"
        placeholder={placeholder}
        value={value}
        onChange={(e) => handleChange(e.target.value)}
        onKeyDown={onKeyDown}
      />
      {open && suggestions.length > 0 && (
        <div className="menu-in absolute top-full right-0 left-0 z-30 mt-1 overflow-hidden rounded-xl border border-[var(--hairline-strong)] bg-[var(--surface)] py-1 shadow-lg">
          {suggestions.map((s, i) => (
            <button
              key={s.email}
              type="button"
              onMouseDown={(e) => e.preventDefault()}
              onMouseEnter={() => setHighlight(i)}
              onClick={() => insert(s)}
              className={`flex w-full items-center gap-2 px-3 py-1.5 text-left ${
                i === highlight ? 'bg-[var(--hover)]' : ''
              }`}
            >
              <Avatar accountId={accountId} suggestion={s} />
              <div className="flex min-w-0 flex-col items-start">
                {s.name && <span className="text-[13px] text-[var(--text-1)]">{s.name}</span>}
                <span className="truncate text-[12px] text-[var(--text-2)]">{s.email}</span>
              </div>
            </button>
          ))}
        </div>
      )}
    </div>
  )
}
