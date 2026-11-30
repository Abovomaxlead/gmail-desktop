/**
 * General tab of Settings: renders GeneralSettingsPanel for the active
 * account, or a placeholder when no account is selected.
 */

import type { Settings } from '../../../../shared/settings'
import type { AccountRow } from '../../../../shared/types'
import { useT } from '../../i18n'
import { GeneralSettingsPanel } from './GeneralSettingsPanel'
import { TabPlaceholder } from './TabPlaceholder'

// General tab (SP-T3): vacation responder, server signature, language, and the
// client-side undo-send window (Decision 8) for the active account. The server
// panel owns the signature editor (with local cache/legacy fallback),
// replacing the old flat-page textarea.
export function GeneralTab({
  account,
  settings,
  onChange,
  onReconnect,
}: {
  account: AccountRow | null
  settings: Settings
  onChange: (partial: Partial<Settings>) => void
  // May return a promise so the panel can refetch after the re-auth completes.
  onReconnect: () => void | Promise<void>
}) {
  const t = useT()
  if (!account) return <TabPlaceholder>{t('placeholder.general')}</TabPlaceholder>
  return (
    <GeneralSettingsPanel
      accountId={account.id}
      accountEmail={account.email}
      settings={settings}
      onChange={onChange}
      onReconnect={onReconnect}
    />
  )
}
