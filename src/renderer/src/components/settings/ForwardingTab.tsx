/**
 * Forwarding tab of Settings: renders ForwardingPanel for the active account,
 * or a placeholder when no account is selected.
 */

import type { AccountRow } from '../../../../shared/types'
import { useT } from '../../i18n'
import { ForwardingPanel } from './ForwardingPanel'
import { TabPlaceholder } from './TabPlaceholder'

// Forwarding read-only card + IMAP/POP toggles (SP-T5), active account.
export function ForwardingTab({ account, onReconnect }: { account: AccountRow | null; onReconnect: () => void | Promise<void> }) {
  const t = useT()
  if (!account) return <TabPlaceholder>{t('placeholder.forwarding')}</TabPlaceholder>
  return <ForwardingPanel accountId={account.id} accountEmail={account.email} onReconnect={onReconnect} />
}
