/**
 * Header search input. Typing never touches the message list: it only fills the
 * dropdown below the bar (SearchSuggestions) with local matches and quick-filter
 * chips. The list is replaced only when the user commits — Enter, clicking "all
 * search results", or running the advanced panel (SearchOptions) behind the
 * options button — via `onSubmit`. Escape or the clear button calls `onClear`
 * to return to the previous view.
 */

import { forwardRef, useEffect, useRef, useState } from 'react'
import type { ThreadRow } from '../../../shared/types'
import { useT } from '../i18n'
import { hasToken, toggleToken } from '../lib/searchQuery'
import { SearchOptions } from './SearchOptions'
import { SearchSuggestions, type SearchChip } from './SearchSuggestions'

/** Quick filters offered above the suggestions, as Gmail does. */
const CHIPS: { token: string; key: string }[] = [
  { token: 'has:attachment', key: 'search.chip.hasAttachment' },
  { token: 'newer_than:7d', key: 'search.chip.last7Days' },
  { token: 'from:me', key: 'search.chip.fromMe' },
]

const SUGGESTION_LIMIT = 6

export const SearchBar = forwardRef<HTMLInputElement, {
  /** Local-only lookup for the dropdown. Must not change the current view. */
  onSuggest: (query: string, limit: number) => Promise<ThreadRow[]>
  onSubmit: (query: string) => void
  onOpenThread: (threadId: string) => void
  onClear: () => void
}>(function SearchBar({ onSuggest, onSubmit, onOpenThread, onClear }, forwardedRef) {
  const t = useT()
  const [value, setValue] = useState('')
  const [focused, setFocused] = useState(false)
  const [dropdownOpen, setDropdownOpen] = useState(false)
  const [optionsOpen, setOptionsOpen] = useState(false)
  const [suggestions, setSuggestions] = useState<ThreadRow[]>([])
  const [loading, setLoading] = useState(false)
  const [active, setActive] = useState(-1)
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const containerRef = useRef<HTMLDivElement>(null)
  const inputRef = useRef<HTMLInputElement | null>(null)
  // Only the newest lookup may write state; a slower earlier one is stale.
  const requestId = useRef(0)

  const setInputRef = (el: HTMLInputElement | null): void => {
    inputRef.current = el
    if (typeof forwardedRef === 'function') forwardedRef(el)
    else if (forwardedRef) forwardedRef.current = el
  }

  const suggest = (v: string): void => {
    clearTimeout(timer.current)
    const q = v.trim()
    if (!q) {
      requestId.current += 1
      setSuggestions([])
      setLoading(false)
      return
    }
    setLoading(true)
    timer.current = setTimeout(() => {
      const id = ++requestId.current
      void onSuggest(q, SUGGESTION_LIMIT)
        .then((rows) => {
          if (id !== requestId.current) return
          setSuggestions(rows.slice(0, SUGGESTION_LIMIT))
          setLoading(false)
        })
        .catch(() => {
          if (id !== requestId.current) return
          setSuggestions([])
          setLoading(false)
        })
    }, 180)
  }

  const change = (v: string): void => {
    setValue(v)
    setActive(-1)
    setDropdownOpen(v.trim().length > 0)
    if (v.trim().length > 0) setOptionsOpen(false)
    suggest(v)
  }

  // Empties the box and returns to the previous view. Leaves the options panel
  // as it is, so its "Clear" button can reset the fields without closing.
  const resetQuery = (): void => {
    clearTimeout(timer.current)
    requestId.current += 1
    setValue('')
    setSuggestions([])
    setLoading(false)
    setActive(-1)
    setDropdownOpen(false)
    onClear()
  }

  const clear = (): void => {
    resetQuery()
    setOptionsOpen(false)
  }

  const submit = (query: string): void => {
    const q = query.trim()
    if (!q) return
    clearTimeout(timer.current)
    setValue(q)
    setDropdownOpen(false)
    setOptionsOpen(false)
    setActive(-1)
    inputRef.current?.blur()
    onSubmit(q)
  }

  const pick = (threadId: string): void => {
    setDropdownOpen(false)
    setActive(-1)
    onOpenThread(threadId)
  }

  const toggleChip = (token: string): void => {
    const next = toggleToken(value, token)
    setValue(next)
    setActive(-1)
    suggest(next)
    inputRef.current?.focus()
  }

  // A click that lands outside the bar closes the panels. Blur alone is not
  // enough: clicking a non-focusable area of the app never moves focus.
  useEffect(() => {
    if (!dropdownOpen && !optionsOpen) return
    const onDown = (e: MouseEvent): void => {
      if (containerRef.current?.contains(e.target as Node)) return
      setDropdownOpen(false)
      setOptionsOpen(false)
    }
    document.addEventListener('mousedown', onDown)
    return () => document.removeEventListener('mousedown', onDown)
  }, [dropdownOpen, optionsOpen])

  const hasQuery = value.length > 0
  const barActive = focused || hasQuery
  const panelOpen = optionsOpen || (dropdownOpen && hasQuery)

  return (
    <div ref={containerRef} className="relative w-full max-w-[720px]">
      <div
        className={`flex h-12 w-full items-center gap-2.5 border border-transparent pr-2 pl-3 ${
          panelOpen ? 'rounded-t-lg' : 'rounded-lg'
        } ${
          barActive || panelOpen
            ? 'bg-[var(--surface)] shadow-[0_1px_6px_rgba(32,33,36,.18)]'
            : 'bg-[var(--surface-raised)]'
        }`}
      >
        <button
          type="button"
          aria-label={t('search.placeholder')}
          onClick={() => (hasQuery ? submit(value) : inputRef.current?.focus())}
          className="flex size-8 shrink-0 items-center justify-center rounded-full text-[var(--text-2)] hover:bg-[var(--hover)]"
        >
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
            <circle cx="11" cy="11" r="7" />
            <line x1="21" y1="21" x2="16.5" y2="16.5" />
          </svg>
        </button>
        <input
          ref={setInputRef}
          className="w-full min-w-0 bg-transparent text-base text-[var(--text-1)] outline-none placeholder:text-[var(--text-2)]"
          placeholder={t('search.placeholder')}
          value={value}
          onChange={(e) => change(e.target.value)}
          onFocus={() => {
            setFocused(true)
            if (value.trim() && !optionsOpen) {
              setDropdownOpen(true)
              if (suggestions.length === 0) suggest(value)
            }
          }}
          onBlur={(e) => {
            setFocused(false)
            // Focus moving inside the bar or its panels keeps them open.
            if (containerRef.current?.contains(e.relatedTarget as Node)) return
            setDropdownOpen(false)
          }}
          onKeyDown={(e) => {
            if (e.key === 'ArrowDown' && dropdownOpen && suggestions.length > 0) {
              e.preventDefault()
              setActive((i) => (i + 1 >= suggestions.length ? -1 : i + 1))
              return
            }
            if (e.key === 'ArrowUp' && dropdownOpen && suggestions.length > 0) {
              e.preventDefault()
              setActive((i) => (i <= -1 ? suggestions.length - 1 : i - 1))
              return
            }
            if (e.key === 'Enter' && value.trim()) {
              e.preventDefault()
              const target = active >= 0 ? suggestions[active] : undefined
              if (target) pick(target.id)
              else submit(value)
              return
            }
            if (e.key === 'Escape') {
              // Step back out: panel first, then the dropdown, then the query.
              if (optionsOpen) setOptionsOpen(false)
              else if (dropdownOpen) setDropdownOpen(false)
              else clear()
            }
          }}
        />
        {hasQuery && (
          <button
            type="button"
            onClick={clear}
            className="flex size-9 shrink-0 items-center justify-center rounded-full text-[var(--text-2)] hover:bg-[var(--hover)]"
          >
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
              <line x1="18" y1="6" x2="6" y2="18" />
              <line x1="6" y1="6" x2="18" y2="18" />
            </svg>
          </button>
        )}
        <button
          type="button"
          title={optionsOpen ? t('searchOptions.close') : t('search.options')}
          aria-label={optionsOpen ? t('searchOptions.close') : t('search.options')}
          aria-expanded={optionsOpen}
          onClick={() => {
            setDropdownOpen(false)
            setOptionsOpen((o) => !o)
          }}
          className={`flex size-9 shrink-0 items-center justify-center rounded-full hover:bg-[var(--hover)] ${
            optionsOpen ? 'text-[var(--accent)]' : 'text-[var(--text-2)]'
          }`}
        >
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
            <line x1="7" y1="7" x2="21" y2="7" />
            <line x1="3" y1="7" x2="4" y2="7" />
            <line x1="10" y1="12" x2="21" y2="12" />
            <line x1="3" y1="12" x2="6" y2="12" />
            <line x1="15" y1="17" x2="21" y2="17" />
            <line x1="3" y1="17" x2="11" y2="17" />
          </svg>
        </button>
      </div>

      {optionsOpen && (
        <SearchOptions query={value} onSubmit={submit} onReset={resetQuery} onClose={() => setOptionsOpen(false)} />
      )}

      {!optionsOpen && dropdownOpen && hasQuery && (
        <SearchSuggestions
          query={value.trim()}
          chips={CHIPS.map<SearchChip>((c) => ({
            token: c.token,
            label: t(c.key as Parameters<typeof t>[0]),
            active: hasToken(value, c.token),
          }))}
          suggestions={suggestions}
          loading={loading}
          activeIndex={active}
          onToggleChip={toggleChip}
          onPick={pick}
          onSubmit={() => submit(value)}
        />
      )}
    </div>
  )
})
