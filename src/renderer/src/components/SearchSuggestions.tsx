/**
 * The dropdown that hangs under the search bar while typing: a row of
 * quick-filter chips (has attachment / last 7 days / from me), up to a handful
 * of matching threads from the local store, and a final "all search results"
 * row that runs the full Gmail search. Purely presentational — SearchBar owns
 * the query, the fetching and the keyboard cursor.
 */

import type { ThreadRow } from '../../../shared/types'
import { useT } from '../i18n'

export interface SearchChip {
  token: string
  label: string
  active: boolean
}

export function SearchSuggestions({
  query,
  chips,
  suggestions,
  loading,
  activeIndex,
  onToggleChip,
  onPick,
  onSubmit,
}: {
  query: string
  chips: SearchChip[]
  suggestions: ThreadRow[]
  loading: boolean
  /** Index of the keyboard-highlighted suggestion, or -1 for none. */
  activeIndex: number
  onToggleChip: (token: string) => void
  onPick: (threadId: string) => void
  onSubmit: () => void
}) {
  const t = useT()

  return (
    <div
      className="absolute inset-x-0 top-full z-20 overflow-hidden rounded-b-lg bg-[var(--surface)] pb-1 text-[var(--text-1)]"
      style={{ boxShadow: '0 4px 12px rgba(32,33,36,.28)' }}
      // Keep focus in the input: a mousedown here would blur it and close us
      // before the click ever lands.
      onMouseDown={(e) => e.preventDefault()}
    >
      <div className="flex flex-wrap gap-2 px-4 py-3">
        {chips.map((c) => (
          <button
            key={c.token}
            type="button"
            aria-pressed={c.active}
            onClick={() => onToggleChip(c.token)}
            className={`rounded-full border px-3 py-1.5 text-[13px] ${
              c.active
                ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                : 'border-[var(--hairline-strong)] text-[var(--text-1)] hover:bg-[var(--hover)]'
            }`}
          >
            {c.label}
          </button>
        ))}
      </div>

      {suggestions.map((s, i) => (
        <button
          key={s.id}
          type="button"
          onClick={() => onPick(s.id)}
          className={`flex w-full items-center gap-3 border-t border-[var(--hairline)] px-4 py-2 text-left hover:bg-[var(--hover)]${
            i === activeIndex ? ' bg-[var(--hover)]' : ''
          }`}
        >
          <svg
            className="size-5 shrink-0 text-[var(--text-2)]"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.6"
          >
            <rect x="2.5" y="5" width="19" height="14" rx="2" />
            <path d="M3 7l9 6 9-6" />
          </svg>
          <span className="min-w-0 flex-1">
            <span className={`block truncate text-[13px] ${s.unread ? 'font-semibold' : ''}`}>
              {s.subject || t('common.noSubject')}
            </span>
            <span className="block truncate text-[12px] text-[var(--text-2)]">{s.participants}</span>
          </span>
          <span className="shrink-0 text-[12px] text-[var(--text-2)]">
            {new Date(s.lastMessageAt).toLocaleDateString()}
          </span>
        </button>
      ))}

      <button
        type="button"
        onClick={onSubmit}
        className="flex w-full items-center gap-3 border-t border-[var(--hairline)] px-4 py-2.5 text-left hover:bg-[var(--hover)]"
      >
        <svg
          className="size-5 shrink-0 text-[var(--text-2)]"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          strokeLinecap="round"
        >
          <circle cx="11" cy="11" r="7" />
          <line x1="21" y1="21" x2="16.5" y2="16.5" />
        </svg>
        <span className="min-w-0 flex-1 truncate text-[13px]">
          {t('search.allResults', { query })}
        </span>
        <span className="shrink-0 text-[12px] text-[var(--text-2)]">
          {loading ? t('search.searching') : t('search.pressEnter')}
        </span>
      </button>

      {!loading && suggestions.length === 0 && (
        <div className="border-t border-[var(--hairline)] px-4 py-2 text-[12px] text-[var(--text-2)]">
          {t('search.noLocalMatch')}
        </div>
      )}
    </div>
  )
}
