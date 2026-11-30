/**
 * Filters & Blocked Addresses panel: fetches and manages one account's Gmail
 * filters and blocked senders directly over the gmailSettings:* IPC, with a
 * create-filter form and a reconnect banner when the required scope is missing.
 */

import { useCallback, useEffect, useState, type CSSProperties, type ReactNode } from 'react'
import { api } from '../../api'
import {
  blockFilterFor,
  filterDescribe,
  filterSpecValidate,
  isBlockFilter,
  SYS,
} from '../../../../shared/filters'
import { isScopeError } from '../../../../shared/scope'
import type { FilterRow, FilterSpec, LabelRow } from '../../../../shared/types'
import { useT, type TFunction } from '../../i18n'
import { Trash } from '../icons'
import { Spinner } from '../Spinner'
import { ReconnectBanner } from './ReconnectBanner'

// Filters & Blocked panel (Settings-Parity Task 4). Self-contained: talks to
// the gmailSettings:* IPC directly (server-first), keeping the fetched filter
// list in local state. SP-T2's FiltersTab mounts this; for now SettingsView
// renders it at the bottom (see the SP-T2 relocation marker there).
export function FiltersPanel({
  accountId,
  accountEmail,
  labels,
}: {
  accountId: number
  accountEmail: string
  labels: LabelRow[]
}) {
  const t = useT()
  const [filters, setFilters] = useState<FilterRow[] | null>(null)
  const [scopeErr, setScopeErr] = useState(false)
  const [loadError, setLoadError] = useState<string | null>(null)

  const reload = useCallback(async () => {
    setFilters(null)
    setScopeErr(false)
    setLoadError(null)
    try {
      const res = await api.listFilters(accountId)
      if (isScopeError(res)) {
        setScopeErr(true)
        setFilters([])
        return
      }
      setFilters(res)
    } catch (e) {
      setLoadError(e instanceof Error ? e.message : t('filters.loadFailed'))
      setFilters([])
    }
  }, [accountId, t])

  useEffect(() => {
    void reload()
  }, [reload])

  const userLabels = labels.filter((l) => l.type === 'user')
  const blocked = (filters ?? [])
    .map((f) => ({ id: f.id, address: isBlockFilter(f) }))
    .filter((b): b is { id: string; address: string } => b.address !== null)
  // Filters shown in the main list exclude the ones surfaced as blocked rows.
  const listed = (filters ?? []).filter((f) => isBlockFilter(f) === null)

  const remove = async (id: string) => {
    const res = await api.deleteFilter(accountId, id)
    if (isScopeError(res)) setScopeErr(true)
    void reload()
  }

  const create = async (spec: FilterSpec): Promise<string | null> => {
    const res = await api.createFilter(accountId, spec)
    if (isScopeError(res)) {
      setScopeErr(true)
      return t('filters.reconnectToManage')
    }
    await reload()
    return null
  }

  return (
    <div style={{ marginTop: 8 }}>
      <SectionLabel>{t('filters.sectionLabel')}</SectionLabel>
      <div style={{ fontSize: 13, color: 'var(--text-2)', marginTop: 2 }}>
        {t('common.settingsFor', { email: accountEmail })}
      </div>

      {scopeErr && (
        <ReconnectBanner
          accountEmail={accountEmail}
          onReconnect={() => {
            // Reconnect via the re-auth flow, then reload once the scope is granted.
            void api.addAccount().then(() => reload())
          }}
        />
      )}

      {loadError && (
        <div style={{ ...cardStyle, color: 'var(--danger)', fontSize: 13 }}>{loadError}</div>
      )}

      {filters === null ? (
        <div className="flex items-center gap-2" style={{ ...cardStyle, color: 'var(--text-2)', fontSize: 13 }} role="status" aria-live="polite">
          <Spinner size={14} /> {t('filters.loading')}
        </div>
      ) : (
        <>
          <CreateFilterForm labels={userLabels} onCreate={create} />

          <SectionHeading>{t('filters.heading')}</SectionHeading>
          {listed.length === 0 ? (
            <div style={{ ...cardStyle, color: 'var(--text-2)', fontSize: 13 }}>{t('filters.none')}</div>
          ) : (
            listed.map((f) => {
              const d = filterDescribe(f, labels, t)
              return (
                <div key={f.id} style={{ ...cardStyle, display: 'flex', gap: 12, alignItems: 'flex-start' }}>
                  <div style={{ minWidth: 0, flex: 1 }}>
                    <div style={{ fontSize: 13, color: 'var(--text-1)' }}>
                      <b>{t('filters.matches')}</b> {d.matches}
                    </div>
                    <div style={{ fontSize: 13, color: 'var(--text-2)', marginTop: 2 }}>
                      <b>{t('filters.doThis')}</b> {d.actions || t('filters.emptyDash')}
                    </div>
                  </div>
                  <button
                    type="button"
                    title={t('filters.deleteFilter')}
                    aria-label={t('filters.deleteFilter')}
                    onClick={() => {
                      if (confirm(t('filters.deleteConfirm'))) void remove(f.id)
                    }}
                    style={iconButtonStyle}
                  >
                    <Trash size={18} />
                  </button>
                </div>
              )
            })
          )}

          <BlockedSection
            accountEmail={accountEmail}
            blocked={blocked}
            onUnblock={(id) => {
              if (confirm(t('filters.unblockConfirm'))) void remove(id)
            }}
            onBlock={(addr) => create(blockFilterFor(addr))}
          />
        </>
      )}
    </div>
  )
}

// --- create-filter form --------------------------------------------------

function CreateFilterForm({
  labels,
  onCreate,
}: {
  labels: LabelRow[]
  onCreate: (spec: FilterSpec) => Promise<string | null>
}) {
  const t = useT()
  const [open, setOpen] = useState(false)
  const [from, setFrom] = useState('')
  const [to, setTo] = useState('')
  const [subject, setSubject] = useState('')
  const [query, setQuery] = useState('')
  const [negatedQuery, setNegatedQuery] = useState('')
  const [hasAttachment, setHasAttachment] = useState(false)
  const [skipInbox, setSkipInbox] = useState(false)
  const [markRead, setMarkRead] = useState(false)
  const [star, setStar] = useState(false)
  const [del, setDel] = useState(false)
  const [neverSpam, setNeverSpam] = useState(false)
  const [applyLabel, setApplyLabel] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const reset = () => {
    setFrom('')
    setTo('')
    setSubject('')
    setQuery('')
    setNegatedQuery('')
    setHasAttachment(false)
    setSkipInbox(false)
    setMarkRead(false)
    setStar(false)
    setDel(false)
    setNeverSpam(false)
    setApplyLabel('')
    setError(null)
  }

  const buildSpec = (): FilterSpec => {
    const criteria: FilterSpec['criteria'] = {}
    if (from.trim()) criteria.from = from.trim()
    if (to.trim()) criteria.to = to.trim()
    if (subject.trim()) criteria.subject = subject.trim()
    if (query.trim()) criteria.query = query.trim()
    if (negatedQuery.trim()) criteria.negatedQuery = negatedQuery.trim()
    if (hasAttachment) criteria.hasAttachment = true
    const addLabelIds: string[] = []
    const removeLabelIds: string[] = []
    if (skipInbox) removeLabelIds.push(SYS.INBOX)
    if (markRead) removeLabelIds.push(SYS.UNREAD)
    if (star) addLabelIds.push(SYS.STARRED)
    if (applyLabel) addLabelIds.push(applyLabel)
    if (del) addLabelIds.push(SYS.TRASH)
    if (neverSpam) removeLabelIds.push(SYS.SPAM)
    return { criteria, actions: { addLabelIds, removeLabelIds } }
  }

  const submit = async () => {
    const spec = buildSpec()
    const invalid = filterSpecValidate(spec, t)
    if (invalid) {
      setError(invalid)
      return
    }
    setBusy(true)
    try {
      const err = await onCreate(spec)
      if (err) {
        setError(err)
        return
      }
      reset()
      setOpen(false)
    } catch (e) {
      // A non-scope server error throws out of createFilter; surface it inline
      // instead of leaving the form silently stuck.
      setError(e instanceof Error ? e.message : t('filters.createFailed'))
    } finally {
      // setBusy(false) must run on every path or the form stays disabled.
      setBusy(false)
    }
  }

  if (!open) {
    return (
      <div style={{ marginTop: 12 }}>
        <button type="button" onClick={() => setOpen(true)} style={pillButtonStyle}>
          {t('filters.createNew')}
        </button>
      </div>
    )
  }

  return (
    <div style={{ ...cardStyle, marginTop: 12 }}>
      <div style={{ fontSize: 13, fontWeight: 600, color: 'var(--text-1)', marginBottom: 8 }}>
        {t('filters.createNew')}
      </div>
      <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
        <Field label={t('filters.field.from')} value={from} onChange={setFrom} />
        <Field label={t('filters.field.to')} value={to} onChange={setTo} />
        <Field label={t('filters.field.subject')} value={subject} onChange={setSubject} />
        <Field label={t('filters.field.hasWords')} value={query} onChange={setQuery} />
        <Field label={t('filters.field.doesntHave')} value={negatedQuery} onChange={setNegatedQuery} />
        <label style={checkboxRowStyle}>
          <input type="checkbox" checked={hasAttachment} onChange={(e) => setHasAttachment(e.target.checked)} />
          {t('filters.field.hasAttachment')}
        </label>
      </div>

      <div style={{ fontSize: 12, fontWeight: 600, color: 'var(--text-2)', marginTop: 12, marginBottom: 6 }}>
        {t('filters.thenDoThis')}
      </div>
      <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6 }}>
        <label style={checkboxRowStyle}>
          <input type="checkbox" checked={skipInbox} onChange={(e) => setSkipInbox(e.target.checked)} />
          {t('filters.action.skipInbox')}
        </label>
        <label style={checkboxRowStyle}>
          <input type="checkbox" checked={markRead} onChange={(e) => setMarkRead(e.target.checked)} />
          {t('filters.action.markRead')}
        </label>
        <label style={checkboxRowStyle}>
          <input type="checkbox" checked={star} onChange={(e) => setStar(e.target.checked)} />
          {t('filters.action.star')}
        </label>
        <label style={checkboxRowStyle}>
          <input type="checkbox" checked={del} onChange={(e) => setDel(e.target.checked)} />
          {t('filters.action.delete')}
        </label>
        <label style={checkboxRowStyle}>
          <input type="checkbox" checked={neverSpam} onChange={(e) => setNeverSpam(e.target.checked)} />
          {t('filters.action.neverSpam')}
        </label>
        <label style={{ ...checkboxRowStyle, gap: 6 }}>
          {t('filters.action.applyLabel')}
          <select value={applyLabel} onChange={(e) => setApplyLabel(e.target.value)} style={selectStyle}>
            <option value="">{t('filters.action.choose')}</option>
            {labels.map((l) => (
              <option key={l.id} value={l.id}>
                {l.name}
              </option>
            ))}
          </select>
        </label>
      </div>

      {error && <div style={{ color: 'var(--danger)', fontSize: 13, marginTop: 8 }}>{error}</div>}

      <div style={{ display: 'flex', gap: 8, marginTop: 12 }}>
        <button type="button" onClick={submit} disabled={busy} style={{ ...pillButtonStyle, opacity: busy ? 0.6 : 1 }}>
          {busy ? t('filters.creating') : t('filters.createFilter')}
        </button>
        <button
          type="button"
          onClick={() => {
            reset()
            setOpen(false)
          }}
          style={pillButtonStyle}
        >
          {t('common.cancel')}
        </button>
      </div>
    </div>
  )
}

// --- blocked addresses ---------------------------------------------------

function BlockedSection({
  accountEmail,
  blocked,
  onUnblock,
  onBlock,
}: {
  accountEmail: string
  blocked: { id: string; address: string }[]
  onUnblock: (id: string) => void
  onBlock: (addr: string) => Promise<string | null>
}) {
  const t = useT()
  const [addr, setAddr] = useState('')
  const [busy, setBusy] = useState(false)

  const block = async () => {
    const trimmed = addr.trim()
    if (!trimmed) return
    setBusy(true)
    try {
      const err = await onBlock(trimmed)
      if (!err) setAddr('')
    } catch {
      // Keep the typed address so the user can retry after a server error.
    } finally {
      // setBusy(false) must run on every path or the Block button stays stuck.
      setBusy(false)
    }
  }

  return (
    <>
      <SectionHeading>{t('filters.blockedHeading')}</SectionHeading>
      <div style={{ fontSize: 13, color: 'var(--text-2)', marginBottom: 8 }}>
        {t('filters.blockedDesc', { email: accountEmail })}
      </div>
      <div style={{ display: 'flex', gap: 8, marginBottom: 10 }}>
        <input
          type="text"
          value={addr}
          placeholder="name@example.com"
          onChange={(e) => setAddr(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void block()
          }}
          style={{ ...inputStyle, flex: 1 }}
        />
        <button type="button" onClick={block} disabled={busy || !addr.trim()} style={{ ...pillButtonStyle, opacity: busy || !addr.trim() ? 0.6 : 1 }}>
          {t('filters.blockAddress')}
        </button>
      </div>
      {blocked.length === 0 ? (
        <div style={{ ...cardStyle, color: 'var(--text-2)', fontSize: 13 }}>{t('filters.noBlocked')}</div>
      ) : (
        blocked.map((b) => (
          <div key={b.id} style={{ ...cardStyle, display: 'flex', alignItems: 'center', gap: 12 }}>
            <span style={{ flex: 1, fontSize: 13, color: 'var(--text-1)' }}>{b.address}</span>
            <button type="button" onClick={() => onUnblock(b.id)} style={pillButtonStyle}>
              {t('filters.unblock')}
            </button>
          </div>
        ))
      )}
    </>
  )
}

// --- small shared bits ---------------------------------------------------

function Field({ label, value, onChange }: { label: string; value: string; onChange: (v: string) => void }) {
  return (
    <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 12, color: 'var(--text-2)' }}>
      {label}
      <input type="text" value={value} onChange={(e) => onChange(e.target.value)} style={inputStyle} />
    </label>
  )
}

function SectionLabel({ children }: { children: ReactNode }) {
  return (
    <div
      style={{
        fontSize: 13,
        fontWeight: 500,
        color: 'var(--text-2)',
        textTransform: 'uppercase',
        letterSpacing: '.04em',
        paddingTop: 24,
        borderTop: '1px solid var(--hairline-strong)',
      }}
    >
      {children}
    </div>
  )
}

function SectionHeading({ children }: { children: ReactNode }) {
  return (
    <div
      style={{
        fontSize: 12,
        fontWeight: 600,
        color: 'var(--text-2)',
        textTransform: 'uppercase',
        letterSpacing: '.4px',
        marginTop: 20,
        marginBottom: 8,
      }}
    >
      {children}
    </div>
  )
}

const cardStyle: CSSProperties = {
  border: '1px solid var(--hairline-strong)',
  borderRadius: 10,
  padding: '12px 14px',
  marginBottom: 8,
  background: 'var(--surface)',
}

const inputStyle: CSSProperties = {
  border: '1px solid var(--hairline-strong)',
  borderRadius: 8,
  fontSize: 13,
  padding: '7px 9px',
  background: 'var(--surface)',
  color: 'var(--text-1)',
  outline: 'none',
}

const selectStyle: CSSProperties = {
  border: '1px solid var(--hairline-strong)',
  borderRadius: 8,
  padding: '6px 8px',
  fontSize: 13,
  color: 'var(--text-1)',
  background: 'var(--surface)',
  cursor: 'pointer',
}

const checkboxRowStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: 8,
  fontSize: 13,
  color: 'var(--text-1)',
}

const pillButtonStyle: CSSProperties = {
  borderRadius: 18,
  padding: '8px 18px',
  fontSize: 13,
  cursor: 'pointer',
  border: '1px solid var(--hairline-strong)',
  background: 'var(--surface)',
  color: 'var(--text-1)',
}

const iconButtonStyle: CSSProperties = {
  flex: 'none',
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  border: 'none',
  background: 'transparent',
  cursor: 'pointer',
  fontSize: 15,
  padding: 4,
  borderRadius: 8,
  color: 'var(--text-2)',
}
