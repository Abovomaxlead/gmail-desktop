/**
 * General-settings panel: a self-contained editor for one account's vacation
 * responder, Gmail send-as signature, and Gmail display language (all
 * server-first over gmailSettings:* IPC), plus the client-side undo-send window.
 */

import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import { api } from '../../api'
import { isScopeError, isUnavailable } from '../../../../shared/scope'
import { resolveSignature, type Settings, type SignatureSource, type UndoSendSeconds } from '../../../../shared/settings'
import { vacationValidate } from '../../../../shared/vacation'
import { stripActiveMarkup } from '../../../../shared/html'
import type { VacationSettings } from '../../../../shared/types'
import { useT } from '../../i18n'
import { ReconnectBanner } from './ReconnectBanner'
import { SignatureEditor } from './SignatureEditor'

// Common Gmail display-language locales (label + code). The setting edits the
// GMAIL server-side display language only; the app's own UI stays English.
const LOCALES: { code: string; label: string }[] = [
  { code: 'en', label: 'English (US)' },
  { code: 'en-GB', label: 'English (UK)' },
  { code: 'nl', label: 'Nederlands' },
  { code: 'de', label: 'Deutsch' },
  { code: 'fr', label: 'Français' },
  { code: 'es', label: 'Español' },
  { code: 'it', label: 'Italiano' },
  { code: 'pt-BR', label: 'Português (Brasil)' },
  { code: 'ja', label: '日本語' },
]

const EMPTY_VACATION: VacationSettings = {
  enabled: false,
  subject: '',
  bodyPlainText: '',
  restrictToContacts: false,
}

// --- pure epoch-ms ⇄ <input type="date"> helpers (local calendar day) ---
function msToDateInput(ms: number | undefined): string {
  if (ms === undefined) return ''
  const d = new Date(ms)
  const y = d.getFullYear()
  const m = String(d.getMonth() + 1).padStart(2, '0')
  const day = String(d.getDate()).padStart(2, '0')
  return `${y}-${m}-${day}`
}
function dateInputToMs(value: string): number | undefined {
  if (!value) return undefined
  const [y, m, d] = value.split('-').map(Number)
  if (!y || !m || !d) return undefined
  return new Date(y, m - 1, d).getTime()
}

// --- shared token styles (mirrors the SettingsView design grammar) ---
const fieldStyle: CSSProperties = {
  width: '100%',
  border: '1px solid var(--hairline-strong)',
  borderRadius: 8,
  background: 'var(--surface)',
  color: 'var(--text-1)',
  fontSize: 14,
  padding: '10px 12px',
  outline: 'none',
}
const selectStyle: CSSProperties = {
  flex: 'none',
  border: '1px solid var(--hairline-strong)',
  borderRadius: 8,
  padding: '8px 12px',
  fontSize: 13,
  color: 'var(--text-1)',
  background: 'var(--surface)',
  cursor: 'pointer',
  outline: 'none',
}
const dateStyle: CSSProperties = {
  border: '1px solid var(--hairline-strong)',
  borderRadius: 8,
  fontSize: 13,
  padding: '6px 8px',
  background: 'var(--surface)',
  color: 'var(--text-1)',
  outline: 'none',
}

function savePillStyle(disabled: boolean): CSSProperties {
  return {
    flex: 'none',
    borderRadius: 18,
    padding: '9px 22px',
    fontSize: 13,
    fontWeight: 500,
    cursor: disabled ? 'default' : 'pointer',
    border: '1px solid var(--accent)',
    background: disabled ? 'var(--accent-soft)' : 'var(--accent)',
    color: disabled ? 'var(--accent)' : 'var(--on-accent)',
    opacity: disabled ? 0.7 : 1,
  }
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
        marginTop: 28,
        marginBottom: 12,
      }}
    >
      {children}
    </div>
  )
}

function Toggle({ on, onToggle, label }: { on: boolean; onToggle: () => void; label: string }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      onClick={onToggle}
      style={{
        flex: 'none',
        position: 'relative',
        width: 40,
        height: 22,
        borderRadius: 11,
        border: 'none',
        cursor: 'pointer',
        background: on ? 'var(--accent)' : '#bdc1c6',
        transition: 'background .14s',
      }}
    >
      <span
        style={{
          position: 'absolute',
          top: 3,
          left: on ? undefined : 3,
          right: on ? 3 : undefined,
          width: 16,
          height: 16,
          borderRadius: '50%',
          background: '#fff',
        }}
      />
    </button>
  )
}

function SavedHint({ show }: { show: boolean }) {
  const t = useT()
  if (!show) return null
  return <span style={{ fontSize: 13, color: 'var(--text-2)' }}>{t('common.saved')}</span>
}

const UNDO_SECONDS: UndoSendSeconds[] = [5, 10, 20, 30]

/**
 * Self-contained General-settings editor (Settings-Parity Task 3): vacation
 * responder, server signature, and Gmail display language for ONE account.
 * Every mutation is server-first through the gmailSettings:* IPC; a
 * 403-insufficient-scope result flips a per-tab reconnect strip and, for the
 * signature, falls back to the local cache / legacy global. SP-T2 mounts this
 * inside its GeneralTab.
 */
export function GeneralSettingsPanel({
  accountId,
  accountEmail,
  settings,
  onChange,
  onReconnect,
}: {
  accountId: number
  accountEmail: string
  // Client-side send behaviors that live on Gmail's General tab (Decision 8).
  settings: Settings
  onChange: (partial: Partial<Settings>) => void
  // Re-auth trigger. Defaults to the add-account OAuth flow (which re-consents
  // the new scope for this email); SP-T2 may pass a dedicated reconnect. May
  // return a promise so the panel can refetch once the re-auth completes.
  onReconnect?: () => void | Promise<void>
}) {
  const t = useT()
  const [scopeOk, setScopeOk] = useState(true)
  const [loadError, setLoadError] = useState(false)
  // Bumped to force a refetch (retry button, successful reconnect).
  const [reloadKey, setReloadKey] = useState(0)

  // Vacation
  const [vacation, setVacation] = useState<VacationSettings>(EMPTY_VACATION)
  const [vacError, setVacError] = useState<string | null>(null)
  const [vacSaving, setVacSaving] = useState(false)
  const [vacSaved, setVacSaved] = useState(false)

  // Signature
  const [signature, setSignature] = useState('')
  const [sigSource, setSigSource] = useState<SignatureSource>('server')
  const [sigSaving, setSigSaving] = useState(false)
  const [sigSaved, setSigSaved] = useState(false)

  // Language
  const [language, setLanguage] = useState('')
  const [langSaving, setLangSaving] = useState(false)
  const [langSaved, setLangSaved] = useState(false)

  const savedTimers = useRef<ReturnType<typeof setTimeout>[]>([])
  const flashSaved = (set: (v: boolean) => void) => {
    set(true)
    const t = setTimeout(() => set(false), 2500)
    savedTimers.current.push(t)
  }
  useEffect(() => () => savedTimers.current.forEach(clearTimeout), [])

  // Run the re-auth flow, then refetch so a freshly-granted scope is reflected
  // without switching tabs (mirrors FiltersPanel's addAccount().then(reload)).
  const doReconnect = () => {
    const run = onReconnect ?? (() => api.addAccount().then(() => undefined))
    void Promise.resolve(run()).then(() => setReloadKey((k) => k + 1))
  }

  // Load everything on mount / account change / reload bump. A stale flag
  // guards against a fast account switch resolving out of order.
  useEffect(() => {
    let current = true
    setScopeOk(true)
    setLoadError(false)
    ;(async () => {
      const [vacRes, sigRes, sigCache, globalSettings, langRes] = await Promise.all([
        api.getVacation(accountId),
        api.getSignature(accountId),
        api.getSignatureCache(accountId),
        api.getSettings(),
        api.getLanguage(accountId),
      ])
      if (!current) return

      const anyScopeError = isScopeError(vacRes) || isScopeError(sigRes) || isScopeError(langRes)
      if (anyScopeError) setScopeOk(false)

      setVacation(isScopeError(vacRes) ? EMPTY_VACATION : vacRes)
      setVacError(null)

      const resolved = resolveSignature({
        server: isScopeError(sigRes) || isUnavailable(sigRes) ? null : sigRes,
        cache: sigCache,
        legacy: globalSettings.signature,
      })
      setSignature(resolved.value)
      setSigSource(resolved.source)

      setLanguage(isScopeError(langRes) ? '' : langRes)
    })().catch(() => {
      // A non-scope failure (network drop, 5xx) throws out of the IPC calls;
      // show the inline load-error strip instead of dying silently.
      if (current) setLoadError(true)
    })
    return () => {
      current = false
    }
  }, [accountId, reloadKey])

  const saveVacation = async () => {
    const err = vacationValidate(vacation)
    if (err) {
      setVacError(err)
      return
    }
    setVacError(null)
    setVacSaving(true)
    try {
      const res = await api.setVacation(accountId, vacation)
      if (isScopeError(res)) {
        setScopeOk(false)
        return
      }
      setVacation(res)
      flashSaved(setVacSaved)
    } finally {
      setVacSaving(false)
    }
  }

  const saveSignature = async () => {
    setSigSaving(true)
    try {
      // Sanitize on save (mirrors the on-load strip in the editor) so no
      // frame-active markup reaches Gmail or the offline cache.
      const res = await api.setSignature(accountId, stripActiveMarkup(signature))
      if (isScopeError(res)) {
        setScopeOk(false)
        return
      }
      // No primary sendAs alias — nothing was written; leave the editor as-is.
      if (isUnavailable(res)) return
      setSignature(res)
      setSigSource('server')
      flashSaved(setSigSaved)
    } finally {
      setSigSaving(false)
    }
  }

  const saveLanguage = async (code: string) => {
    // Optimistic; revert to the prior value if the write hits a scope gap
    // (mirrors the vacation/signature savers).
    const previous = language
    setLanguage(code)
    setLangSaving(true)
    try {
      const res = await api.setLanguage(accountId, code)
      if (isScopeError(res)) {
        setLanguage(previous)
        setScopeOk(false)
        return
      }
      setLanguage(res || code)
      flashSaved(setLangSaved)
    } finally {
      setLangSaving(false)
    }
  }

  return (
    <div style={{ maxWidth: 760 }}>
      {/* ActiveAccountHeader-equivalent. SP-T2 supplies the shared header; dedup at integration. */}
      <div style={{ fontSize: 13, color: 'var(--text-2)', marginBottom: 20 }}>{t('common.settingsFor', { email: accountEmail })}</div>

      {!scopeOk && <ReconnectBanner accountEmail={accountEmail} onReconnect={doReconnect} />}

      {loadError && (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 12,
            border: '1px solid var(--hairline-strong)',
            borderRadius: 10,
            padding: '10px 14px',
            fontSize: 13,
            color: 'var(--danger)',
          }}
        >
          {t('general.loadError')}
          <button
            type="button"
            onClick={() => setReloadKey((k) => k + 1)}
            style={{
              border: '1px solid var(--hairline-strong)',
              background: 'var(--surface)',
              borderRadius: 18,
              padding: '5px 14px',
              fontSize: 13,
              cursor: 'pointer',
              color: 'var(--text-1)',
            }}
          >
            {t('common.retry')}
          </button>
        </div>
      )}

      {/* --- Language (Gmail server-side display language, not the app UI) --- */}
      <SectionHeading>{t('general.language.heading')}</SectionHeading>
      <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
        <select
          aria-label={t('general.language.aria')}
          value={LOCALES.some((l) => l.code === language) ? language : ''}
          onChange={(e) => void saveLanguage(e.target.value)}
          disabled={langSaving || !scopeOk}
          style={selectStyle}
        >
          {!LOCALES.some((l) => l.code === language) && (
            <option value="">{language ? t('general.language.current', { code: language }) : t('general.language.select')}</option>
          )}
          {LOCALES.map((l) => (
            <option key={l.code} value={l.code}>
              {l.label}
            </option>
          ))}
        </select>
        <SavedHint show={langSaved} />
      </div>
      <div style={{ fontSize: 12, color: 'var(--text-2)', marginTop: 8 }}>
        {t('general.language.desc', { email: accountEmail })}
      </div>

      {/* --- Signature --- */}
      <SectionHeading>{t('general.signature.heading')}</SectionHeading>
      <SignatureEditor value={signature} onChange={setSignature} />
      <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginTop: 10 }}>
        <button type="button" onClick={() => void saveSignature()} disabled={sigSaving} style={savePillStyle(sigSaving)}>
          {sigSaving ? t('common.saving') : t('general.signature.save')}
        </button>
        <SavedHint show={sigSaved} />
        {sigSource === 'legacy' && (
          <span style={{ fontSize: 12, color: 'var(--text-2)' }}>{t('general.signature.localOnly')}</span>
        )}
        {sigSource === 'cache' && (
          <span style={{ fontSize: 12, color: 'var(--text-2)' }}>{t('general.signature.cached')}</span>
        )}
      </div>
      <div style={{ fontSize: 12, color: 'var(--text-2)', marginTop: 8 }}>
        {t('general.signature.desc')}
      </div>

      {/* --- Vacation responder --- */}
      <SectionHeading>{t('general.vacation.heading')}</SectionHeading>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 24 }}>
        <div style={{ fontSize: 14, color: 'var(--text-1)' }}>{t('general.vacation.autoReply')}</div>
        <Toggle
          on={vacation.enabled}
          onToggle={() => setVacation((v) => ({ ...v, enabled: !v.enabled }))}
          label={t('general.vacation.label')}
        />
      </div>

      {vacation.enabled && (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 14, marginTop: 16 }}>
          <div style={{ display: 'flex', gap: 16, flexWrap: 'wrap' }}>
            <label style={{ display: 'flex', flexDirection: 'column', gap: 6, fontSize: 13, color: 'var(--text-2)' }}>
              {t('general.vacation.firstDay')}
              <input
                type="date"
                aria-label={t('general.vacation.firstDay')}
                value={msToDateInput(vacation.startTime)}
                onChange={(e) => setVacation((v) => ({ ...v, startTime: dateInputToMs(e.target.value) }))}
                style={dateStyle}
              />
            </label>
            <label style={{ display: 'flex', flexDirection: 'column', gap: 6, fontSize: 13, color: 'var(--text-2)' }}>
              {t('general.vacation.lastDay')}
              <input
                type="date"
                aria-label={t('general.vacation.lastDay')}
                value={msToDateInput(vacation.endTime)}
                onChange={(e) => setVacation((v) => ({ ...v, endTime: dateInputToMs(e.target.value) }))}
                style={dateStyle}
              />
            </label>
          </div>
          <input
            type="text"
            aria-label={t('general.vacation.subject')}
            placeholder={t('general.vacation.subject')}
            value={vacation.subject}
            onChange={(e) => setVacation((v) => ({ ...v, subject: e.target.value }))}
            style={fieldStyle}
          />
          <textarea
            aria-label={t('general.vacation.message')}
            placeholder={t('general.vacation.message')}
            value={vacation.bodyPlainText}
            onChange={(e) => setVacation((v) => ({ ...v, bodyPlainText: e.target.value }))}
            style={{ ...fieldStyle, minHeight: 120, resize: 'vertical', lineHeight: 1.6 }}
          />
          <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 13, color: 'var(--text-1)' }}>
            <input
              type="checkbox"
              checked={vacation.restrictToContacts}
              onChange={(e) => setVacation((v) => ({ ...v, restrictToContacts: e.target.checked }))}
            />
            {t('general.vacation.contactsOnly')}
          </label>
        </div>
      )}

      {vacError && <div style={{ fontSize: 13, color: 'var(--danger)', marginTop: 12 }}>{vacError}</div>}

      <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginTop: 16 }}>
        <button type="button" onClick={() => void saveVacation()} disabled={vacSaving} style={savePillStyle(vacSaving)}>
          {vacSaving ? t('common.saving') : t('general.vacation.save')}
        </button>
        <SavedHint show={vacSaved} />
      </div>

      {/* --- Send (client-side; Decision 8) --- */}
      <SectionHeading>{t('general.send.heading')}</SectionHeading>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 24 }}>
        <div>
          <div style={{ fontSize: 14, color: 'var(--text-1)' }}>{t('general.undoSend.title')}</div>
          <div style={{ fontSize: 13, color: 'var(--text-2)', marginTop: 2 }}>
            {t('general.undoSend.desc')}
          </div>
        </div>
        <select
          value={settings.undoSendSeconds}
          onChange={(e) => onChange({ undoSendSeconds: Number(e.target.value) as UndoSendSeconds })}
          aria-label={t('general.undoSend.title')}
          style={selectStyle}
        >
          {UNDO_SECONDS.map((n) => (
            <option key={n} value={n}>
              {t('general.undoSend.seconds', { count: n })}
            </option>
          ))}
        </select>
      </div>
    </div>
  )
}
