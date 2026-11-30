/**
 * The advanced search panel behind the search bar's options button (the
 * sliders icon). Edits the Gmail-style query as fields — from/to/subject, words
 * to include or exclude, attachment/unread/starred flags, a relative date range
 * and the folder to search in — then hands the assembled query string back to
 * SearchBar to run. Opens pre-filled from whatever is already in the box, so
 * toggling the panel never loses the current query.
 */

import { useState } from 'react'
import { useT } from '../i18n'
import {
  buildQuery,
  DATE_WITHIN,
  EMPTY_FIELDS,
  fieldsFromQuery,
  SEARCH_SCOPES,
  type SearchFields,
} from '../lib/searchQuery'

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <label className="flex items-center gap-3 py-1">
      <span className="w-[124px] shrink-0 text-right text-[13px] text-[var(--text-2)]">{label}</span>
      <span className="min-w-0 flex-1">{children}</span>
    </label>
  )
}

const inputClass =
  'w-full rounded-md border border-[var(--hairline-strong)] bg-[var(--surface)] px-2 py-1.5 text-[13px] text-[var(--text-1)] outline-none focus:border-[var(--accent)]'

export function SearchOptions({
  query,
  onSubmit,
  onReset,
  onClose,
}: {
  /** Current search box contents; the panel starts from this. */
  query: string
  onSubmit: (query: string) => void
  onReset: () => void
  onClose: () => void
}) {
  const t = useT()
  const [fields, setFields] = useState<SearchFields>(() => fieldsFromQuery(query))
  const set = <K extends keyof SearchFields>(key: K, value: SearchFields[K]): void =>
    setFields((f) => ({ ...f, [key]: value }))

  const submit = (): void => {
    const built = buildQuery(fields)
    if (built) onSubmit(built)
    else onReset()
    onClose()
  }

  return (
    <div
      role="dialog"
      aria-label={t('searchOptions.title')}
      className="absolute inset-x-0 top-full z-20 rounded-b-lg bg-[var(--surface)] px-4 pt-3 pb-3 text-[var(--text-1)]"
      style={{ boxShadow: '0 4px 12px rgba(32,33,36,.28)' }}
      onMouseDown={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        // Enter anywhere in the panel runs the search; Escape closes it.
        if (e.key === 'Enter') {
          e.preventDefault()
          submit()
        }
        if (e.key === 'Escape') {
          e.stopPropagation()
          onClose()
        }
      }}
    >
      <Row label={t('searchOptions.from')}>
        <input className={inputClass} value={fields.from} onChange={(e) => set('from', e.target.value)} />
      </Row>
      <Row label={t('searchOptions.to')}>
        <input className={inputClass} value={fields.to} onChange={(e) => set('to', e.target.value)} />
      </Row>
      <Row label={t('searchOptions.subject')}>
        <input className={inputClass} value={fields.subject} onChange={(e) => set('subject', e.target.value)} />
      </Row>
      <Row label={t('searchOptions.hasWords')}>
        <input className={inputClass} value={fields.hasWords} onChange={(e) => set('hasWords', e.target.value)} />
      </Row>
      <Row label={t('searchOptions.notWords')}>
        <input className={inputClass} value={fields.notWords} onChange={(e) => set('notWords', e.target.value)} />
      </Row>
      <Row label={t('searchOptions.scope')}>
        <select
          className={inputClass}
          value={fields.scope}
          onChange={(e) => set('scope', e.target.value as SearchFields['scope'])}
        >
          <option value="">{t('searchOptions.scope.anywhere')}</option>
          {SEARCH_SCOPES.map((s) => (
            <option key={s} value={s}>
              {t(`searchOptions.scope.${s}`)}
            </option>
          ))}
        </select>
      </Row>
      <Row label={t('searchOptions.within')}>
        <select
          className={inputClass}
          value={fields.within}
          onChange={(e) => set('within', e.target.value as SearchFields['within'])}
        >
          <option value="">{t('searchOptions.within.any')}</option>
          {DATE_WITHIN.map((d) => (
            <option key={d} value={d}>
              {t(`searchOptions.within.${d}`)}
            </option>
          ))}
        </select>
      </Row>

      <div className="flex flex-wrap items-center gap-4 py-2 pl-[136px] text-[13px]">
        <label className="flex items-center gap-1.5">
          <input
            type="checkbox"
            checked={fields.hasAttachment}
            onChange={(e) => set('hasAttachment', e.target.checked)}
          />
          {t('searchOptions.hasAttachment')}
        </label>
        <label className="flex items-center gap-1.5">
          <input type="checkbox" checked={fields.unread} onChange={(e) => set('unread', e.target.checked)} />
          {t('searchOptions.unread')}
        </label>
        <label className="flex items-center gap-1.5">
          <input type="checkbox" checked={fields.starred} onChange={(e) => set('starred', e.target.checked)} />
          {t('searchOptions.starred')}
        </label>
      </div>

      <div className="flex justify-end gap-2 pt-1">
        <button
          type="button"
          onClick={() => {
            setFields({ ...EMPTY_FIELDS })
            onReset()
          }}
          className="rounded-md px-3 py-1.5 text-[13px] text-[var(--text-2)] hover:bg-[var(--hover)]"
        >
          {t('searchOptions.reset')}
        </button>
        <button
          type="button"
          onClick={submit}
          className="rounded-md bg-[var(--accent)] px-4 py-1.5 text-[13px] font-medium text-white"
        >
          {t('searchOptions.submit')}
        </button>
      </div>
    </div>
  )
}
