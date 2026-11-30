/**
 * Permanent amber strip shown while Google has disconnected one or more
 * accounts. Sits in normal document flow above the account switcher so it
 * pushes the app down instead of covering it, and has no dismiss button: it
 * disappears only once every account is connected again. With a single broken
 * account it reconnects directly; with several it reopens the reconnect modal.
 */

import type { ConnectionAccount } from '../lib/reconnectState'
import { useT } from '../i18n'
import { Warning } from './icons'

const AMBER = '#b06000'

export function ReconnectBar({
  accounts,
  onReconnect,
  onReview,
}: {
  accounts: ConnectionAccount[]
  onReconnect: (accountId: number) => void
  onReview: () => void
}) {
  const t = useT()
  if (accounts.length === 0) return null
  const single = accounts.length === 1 ? accounts[0] : null

  return (
    <div
      role="status"
      className="flex items-center gap-3 px-4 py-2 text-[13px]"
      style={{ background: 'rgba(176,96,0,.12)', color: 'var(--text-1)', borderBottom: `1px solid ${AMBER}` }}
    >
      <span style={{ color: AMBER }} className="flex shrink-0 items-center">
        <Warning size={16} />
      </span>
      <span className="flex-1">
        {single ? t('reconnect.bar.one', { email: single.email }) : t('reconnect.bar.many', { count: accounts.length })}
      </span>
      <button
        type="button"
        className="shrink-0 rounded px-2 py-1 font-medium hover:bg-[var(--hover)]"
        style={{ color: AMBER }}
        onClick={() => (single ? onReconnect(single.id) : onReview())}
      >
        {single ? t('common.reconnect') : t('reconnect.bar.review')}
      </button>
    </div>
  )
}
