/**
 * Blocking modal shown when Google has disconnected one or more accounts. Lists
 * a row per account with its own reconnect button, explains that mail has
 * stopped syncing, and offers "Later" to dismiss (the permanent ReconnectBar
 * stays behind). A failed attempt — wrong Google account, aborted consent — is
 * reported inline on that row and leaves the modal open, because nothing was
 * changed and the account still needs reconnecting.
 */

import { useEffect, useState } from 'react'
import type { ReconnectResult } from '../../../shared/types'
import { reconnectErrorMessage, type ConnectionAccount } from '../lib/reconnectState'
import { useT } from '../i18n'
import { Warning } from './icons'

const AMBER = '#b06000'

export function ReconnectDialog({
  accounts,
  onReconnect,
  onClose,
}: {
  accounts: ConnectionAccount[]
  onReconnect: (accountId: number) => Promise<ReconnectResult>
  onClose: () => void
}) {
  const t = useT()
  const [busyId, setBusyId] = useState<number | null>(null)
  const [errors, setErrors] = useState<Record<number, string>>({})

  // Capture-phase so App's bubble-phase shortcut router never sees the key.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      e.stopPropagation()
      onClose()
    }
    document.addEventListener('keydown', onKeyDown, { capture: true })
    return () => document.removeEventListener('keydown', onKeyDown, { capture: true })
  }, [onClose])

  const attempt = async (accountId: number) => {
    setBusyId(accountId)
    setErrors((prev) => {
      const next = { ...prev }
      delete next[accountId]
      return next
    })
    try {
      const message = reconnectErrorMessage(await onReconnect(accountId), t)
      if (message) setErrors((prev) => ({ ...prev, [accountId]: message }))
    } finally {
      setBusyId(null)
    }
  }

  return (
    <div className="fixed inset-0 z-40 grid place-items-center bg-black/40" onClick={onClose}>
      <div
        role="dialog"
        aria-label={t('reconnect.dialogTitle')}
        onClick={(e) => e.stopPropagation()}
        className="max-h-[80vh] w-[520px] overflow-y-auto rounded-2xl p-6"
        style={{ background: 'var(--surface-raised)', color: 'var(--text-1)', boxShadow: '0 8px 28px rgba(0,0,0,.35)' }}
      >
        <div className="mb-3 flex items-center gap-2" style={{ color: AMBER }}>
          <Warning size={18} />
          <h2 style={{ fontSize: 16, fontWeight: 600 }}>{t('reconnect.dialogTitle')}</h2>
        </div>
        <p className="mb-4" style={{ fontSize: 13, color: 'var(--text-2)' }}>
          {t('reconnect.dialogBody')}
        </p>

        {accounts.map((a) => (
          <div key={a.id} className="py-2.5" style={{ borderTop: '1px solid var(--hairline)' }}>
            <div className="flex items-center justify-between gap-3">
              <span className="min-w-0 flex-1 truncate" style={{ fontSize: 13 }}>
                {a.email}
              </span>
              <button
                type="button"
                disabled={busyId !== null}
                onClick={() => void attempt(a.id)}
                className="shrink-0 rounded-full px-3 py-1.5 text-xs font-medium disabled:opacity-60"
                style={{ background: AMBER, color: '#fff' }}
              >
                {busyId === a.id ? t('reconnect.working') : errors[a.id] ? t('reconnect.retry') : t('common.reconnect')}
              </button>
            </div>
            {errors[a.id] && (
              <p className="mt-1.5" style={{ fontSize: 12, color: AMBER }}>
                {errors[a.id]}
              </p>
            )}
          </div>
        ))}

        <div className="mt-4 flex justify-end" style={{ borderTop: '1px solid var(--hairline)', paddingTop: 12 }}>
          <button
            type="button"
            onClick={onClose}
            className="rounded-full px-3 py-1.5 text-xs font-medium hover:bg-[var(--hover)]"
            style={{ color: 'var(--text-2)' }}
          >
            {t('reconnect.later')}
          </button>
        </div>
      </div>
    </div>
  )
}
