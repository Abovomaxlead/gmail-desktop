/**
 * Reconnect banner: a slim strip shown inside a settings tab when the active
 * account lacks the required Gmail scope, with a button to trigger re-auth.
 */

import { useT } from '../../i18n'

// Slim per-tab strip shown when an account lacks the gmail.settings.basic
// scope. Non-blocking: the rest of the tab still renders. Wired in by later
// settings-parity tasks; exported here so those tasks can drop it in.
export function ReconnectBanner({ accountEmail, onReconnect }: { accountEmail: string; onReconnect: () => void }) {
  const t = useT()
  return (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: 16,
        padding: '10px 14px',
        borderRadius: 8,
        background: 'var(--surface-raised)',
        marginBottom: 16,
      }}
    >
      <span style={{ fontSize: 13, color: 'var(--text-2)' }}>
        {t('reconnect.message', { email: accountEmail })}
      </span>
      <button
        type="button"
        onClick={onReconnect}
        style={{
          flex: 'none',
          border: 'none',
          background: 'none',
          cursor: 'pointer',
          fontSize: 13,
          fontWeight: 500,
          color: 'var(--accent)',
          padding: 0,
        }}
      >
        {t('common.reconnect')}
      </button>
    </div>
  )
}
