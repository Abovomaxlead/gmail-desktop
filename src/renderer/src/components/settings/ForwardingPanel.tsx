/**
 * Forwarding & POP/IMAP panel: shows one account's read-only auto-forwarding
 * status and lets the user toggle IMAP/POP access, reading and writing
 * directly over the gmailSettings:* IPC with a reconnect banner on scope errors.
 */

import { useEffect, useState } from 'react'
import { api } from '../../api'
import { isScopeError } from '../../../../shared/scope'
import type { AutoForwardingStatus } from '../../../../shared/types'
import { useT, type TFunction } from '../../i18n'
import { ActiveAccountHeader } from './ActiveAccountHeader'
import { ReconnectBanner } from './ReconnectBanner'

// Forwarding & POP/IMAP panel (Settings-Parity Task 5). Self-contained: it owns
// its own server reads/writes for one account and renders a minimal reconnect
// strip on a scope error. SP-T2 relocates this into the Forwarding tab shell.

function Toggle({ on, onToggle, label, disabled }: { on: boolean; onToggle: () => void; label: string; disabled?: boolean }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      disabled={disabled}
      onClick={onToggle}
      style={{
        flex: 'none',
        position: 'relative',
        width: 40,
        height: 22,
        borderRadius: 11,
        border: 'none',
        cursor: disabled ? 'default' : 'pointer',
        opacity: disabled ? 0.5 : 1,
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
          transition: 'left .14s, right .14s',
        }}
      />
    </button>
  )
}

function forwardingLabel(f: AutoForwardingStatus, t: TFunction): string {
  if (!f.enabled || !f.emailAddress) return t('forwarding.off')
  const disposition = f.disposition ?? 'leaveInInbox'
  return t('forwarding.to', { email: f.emailAddress, disposition })
}

export function ForwardingPanel({
  accountId,
  accountEmail,
  onReconnect,
}: {
  accountId: number
  accountEmail: string
  // May return a promise so the panel can refetch once the re-auth completes.
  onReconnect: () => void | Promise<void>
}) {
  const t = useT()
  const [forwarding, setForwarding] = useState<AutoForwardingStatus | null>(null)
  const [imapOn, setImapOn] = useState<boolean | null>(null)
  const [popOn, setPopOn] = useState<boolean | null>(null)
  const [scopeError, setScopeError] = useState(false)
  const [loadError, setLoadError] = useState(false)
  // Bumped to force a refetch (retry button, successful reconnect).
  const [reloadKey, setReloadKey] = useState(0)

  useEffect(() => {
    let live = true
    setForwarding(null)
    setImapOn(null)
    setPopOn(null)
    setScopeError(false)
    setLoadError(false)
    void Promise.all([
      api.getAutoForwarding(accountId),
      api.getImap(accountId),
      api.getPop(accountId),
    ])
      .then(([fwd, imap, pop]) => {
        if (!live) return
        if (isScopeError(fwd) || isScopeError(imap) || isScopeError(pop)) {
          setScopeError(true)
          return
        }
        setForwarding(fwd)
        setImapOn(imap)
        setPopOn(pop)
      })
      .catch(() => {
        // Non-scope failure (network drop, 5xx): show the inline error strip
        // with a retry instead of leaving the toggles disabled forever.
        if (live) setLoadError(true)
      })
    return () => {
      live = false
    }
  }, [accountId, reloadKey])

  // Run the re-auth flow, then refetch so a freshly-granted scope is reflected
  // without switching tabs (mirrors FiltersPanel's addAccount().then(reload)).
  const reconnectAndReload = () => {
    void Promise.resolve(onReconnect()).then(() => setReloadKey((k) => k + 1))
  }

  // Server-first toggle with optimistic revert-on-fail: flip locally, call the
  // server, and roll back (surfacing the reconnect strip on a scope error) if
  // the write does not confirm.
  const toggle = (
    current: boolean,
    setLocal: (v: boolean) => void,
    write: (enabled: boolean) => Promise<boolean | { scopeError: true }>,
  ) => {
    const next = !current
    setLocal(next)
    void write(next)
      .then((res) => {
        if (isScopeError(res)) {
          setLocal(current)
          setScopeError(true)
        } else {
          setLocal(res)
        }
      })
      .catch(() => setLocal(current))
  }

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
      <ActiveAccountHeader email={accountEmail} />
      <div
        style={{
          fontSize: 12,
          fontWeight: 600,
          color: 'var(--text-2)',
          textTransform: 'uppercase',
          letterSpacing: '.4px',
          marginTop: 20,
          marginBottom: 2,
        }}
      >
        {t('forwarding.heading')}
      </div>

      {scopeError && <ReconnectBanner accountEmail={accountEmail} onReconnect={reconnectAndReload} />}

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
          {t('forwarding.loadError')}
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

      {/* Read-only forwarding status card */}
      <div
        style={{
          padding: '16px 0',
          borderTop: '1px solid var(--hairline)',
        }}
      >
        <div style={{ fontSize: 14, color: 'var(--text-1)' }}>
          {forwarding ? forwardingLabel(forwarding, t) : t('forwarding.off')}
        </div>
        <div style={{ fontSize: 13, color: 'var(--text-2)', marginTop: 4 }}>
          {t('forwarding.readOnly')}
        </div>
      </div>

      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 24,
          padding: '18px 0',
          borderTop: '1px solid var(--hairline)',
        }}
      >
        <div>
          <div style={{ fontSize: 14, color: 'var(--text-1)' }}>{t('forwarding.imap.title')}</div>
          <div style={{ fontSize: 13, color: 'var(--text-2)', marginTop: 2 }}>
            {t('forwarding.imap.desc')}
          </div>
        </div>
        <Toggle
          on={imapOn === true}
          disabled={imapOn === null}
          onToggle={() => imapOn !== null && toggle(imapOn, setImapOn, (e) => api.setImap(accountId, e))}
          label={t('forwarding.imap.title')}
        />
      </div>

      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 24,
          padding: '18px 0',
          borderTop: '1px solid var(--hairline)',
        }}
      >
        <div>
          <div style={{ fontSize: 14, color: 'var(--text-1)' }}>{t('forwarding.pop.title')}</div>
          <div style={{ fontSize: 13, color: 'var(--text-2)', marginTop: 2 }}>
            {t('forwarding.pop.desc')}
          </div>
        </div>
        <Toggle
          on={popOn === true}
          disabled={popOn === null}
          onToggle={() => popOn !== null && toggle(popOn, setPopOn, (e) => api.setPop(accountId, e))}
          label={t('forwarding.pop.title')}
        />
      </div>
    </div>
  )
}
