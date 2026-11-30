/**
 * Inbox tab of Settings: thin wrapper that forwards its props to InboxPanel.
 */

import type { Settings } from '../../../../shared/settings'
import type { AccountRow } from '../../../../shared/types'
import type { NotifySoundId } from '../../../../shared/sound'
import { InboxPanel } from './InboxPanel'

// Reading pane, page size, and per-account notifications (mute / badge / sound).
export function InboxTab({
  settings,
  onChange,
  accounts,
  onSetMuted,
  onSetBadgeEnabled,
  onSetNotifySound,
}: {
  settings: Settings
  onChange: (partial: Partial<Settings>) => void
  accounts: AccountRow[]
  onSetMuted: (accountId: number, muted: boolean) => void
  onSetBadgeEnabled: (accountId: number, enabled: boolean) => void
  onSetNotifySound: (accountId: number, sound: NotifySoundId) => void
}) {
  return (
    <InboxPanel
      settings={settings}
      onChange={onChange}
      accounts={accounts}
      onSetMuted={onSetMuted}
      onSetBadgeEnabled={onSetBadgeEnabled}
      onSetNotifySound={onSetNotifySound}
    />
  )
}
