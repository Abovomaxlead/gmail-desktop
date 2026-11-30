/**
 * Full-page tabbed Settings screen (General, Labels, Inbox, Accounts,
 * Filters & Blocked, Forwarding & POP/IMAP, Appearance, App). Owns only the
 * active-tab selection; each tab is a dedicated subcomponent under
 * `./settings/` that receives settings/accounts/labels and change callbacks
 * from App as props.
 */

import { useState } from 'react'
import type { Settings } from '../../../shared/settings'
import type { NotifySoundId } from '../../../shared/sound'
import type { AccountRow, LabelRow } from '../../../shared/types'
import { useT } from '../i18n'
import { AccountsTab } from './settings/AccountsTab'
import { AppTab } from './settings/AppTab'
import { AppearanceTab } from './settings/AppearanceTab'
import { FiltersTab } from './settings/FiltersTab'
import { ForwardingTab } from './settings/ForwardingTab'
import { GeneralTab } from './settings/GeneralTab'
import { InboxTab } from './settings/InboxTab'
import { LabelsTab } from './settings/LabelsTab'

// Re-export shared settings components/helpers used by later parity tasks so
// callers keep importing from a stable path.
export { ACCOUNT_SWATCHES } from './settings/primitives'
export { ReconnectBanner } from './settings/ReconnectBanner'
export { ActiveAccountHeader } from './settings/ActiveAccountHeader'

// Stable tab ids (used in the conditionals below); display labels are
// translated via TAB_LABEL_KEYS so switching language never breaks routing.
const TABS = [
  'General',
  'Labels',
  'Inbox',
  'Accounts',
  'Filters & Blocked',
  'Forwarding & POP/IMAP',
  'Appearance',
  'App',
] as const
type TabName = (typeof TABS)[number]

const TAB_LABEL_KEYS: Record<TabName, string> = {
  General: 'settings.tab.general',
  Labels: 'settings.tab.labels',
  Inbox: 'settings.tab.inbox',
  Accounts: 'settings.tab.accounts',
  'Filters & Blocked': 'settings.tab.filters',
  'Forwarding & POP/IMAP': 'settings.tab.forwarding',
  Appearance: 'settings.tab.appearance',
  App: 'settings.tab.app',
}

export function SettingsView({
  settings,
  onChange,
  onBack,
  accounts,
  selectedAccountId,
  onSetMuted,
  onReconnect,
  onSetAccountColor,
  onSetAccountBadgeEnabled,
  onSetNotifySound,
  onRemoveAccount,
  onReorderAccounts,
  defaultMailApp,
  onSetDefaultMailApp,
  onCustomizeShortcuts,
  labels,
  onCreateLabel,
  onRenameLabel,
  onSetLabelColor,
  onDeleteLabel,
}: {
  settings: Settings
  onChange: (partial: Partial<Settings>) => void
  onBack: () => void
  accounts: AccountRow[]
  selectedAccountId: number | null
  onSetMuted: (accountId: number, muted: boolean) => void
  // May return a promise; panels chain a refetch onto its completion so a
  // successful reconnect refreshes the tab without switching away.
  onReconnect: () => void | Promise<void>
  onSetAccountColor: (accountId: number, color: string | null) => void
  onSetAccountBadgeEnabled: (accountId: number, enabled: boolean) => void
  onSetNotifySound: (accountId: number, sound: NotifySoundId) => void
  onRemoveAccount: (account: AccountRow) => void
  onReorderAccounts: (orderedIds: number[]) => void
  // Live OS state (not a stored setting) — whether Gmail currently owns
  // the mailto: protocol; undefined while the initial check is in flight.
  defaultMailApp?: boolean
  onSetDefaultMailApp?: () => void
  onCustomizeShortcuts: () => void
  labels: LabelRow[]
  onCreateLabel: (name: string, colorBg?: string, colorText?: string) => void
  onRenameLabel: (label: LabelRow, name: string) => void
  onSetLabelColor: (label: LabelRow, colorBg: string | null, colorText: string | null) => void
  onDeleteLabel: (label: LabelRow) => void
}) {
  const t = useT()
  const [tab, setTab] = useState<TabName>('General')

  return (
    <div
      className="pane-in"
      style={{ minHeight: 0, width: '100%', overflowY: 'auto', padding: '28px 40px', background: 'var(--surface)' }}
    >
      <div style={{ fontSize: 22, color: 'var(--text-1)', fontWeight: 400, marginBottom: 16 }}>{t('settings.title')}</div>
      <div
        role="tablist"
        aria-label={t('settings.sections')}
        style={{
          display: 'flex',
          flexWrap: 'wrap',
          gap: 4,
          borderBottom: '1px solid var(--hairline-strong)',
          marginBottom: 4,
        }}
      >
        {TABS.map((tabId) => {
          const active = tabId === tab
          return (
            <button
              key={tabId}
              type="button"
              role="tab"
              aria-selected={active}
              onClick={() => setTab(tabId)}
              className="hover:bg-[var(--hover)]"
              style={{
                flex: 'none',
                border: 'none',
                background: 'none',
                cursor: 'pointer',
                fontSize: 14,
                padding: '10px 12px',
                borderBottom: `2px solid ${active ? 'var(--accent)' : 'transparent'}`,
                color: active ? 'var(--text-1)' : 'var(--text-2)',
                marginBottom: -1,
                whiteSpace: 'nowrap',
              }}
            >
              {t(TAB_LABEL_KEYS[tabId])}
            </button>
          )
        })}
      </div>
      <div style={{ maxWidth: 760 }}>
        <div key={tab} className="fade-in" style={{ display: 'flex', flexDirection: 'column' }}>
          {tab === 'General' && (
            <GeneralTab
              account={accounts.find((a) => a.id === selectedAccountId) ?? accounts[0] ?? null}
              settings={settings}
              onChange={onChange}
              onReconnect={onReconnect}
            />
          )}
          {tab === 'Labels' && (
            <LabelsTab
              labels={labels}
              onCreate={onCreateLabel}
              onRename={onRenameLabel}
              onSetColor={onSetLabelColor}
              onDelete={onDeleteLabel}
            />
          )}
          {tab === 'Inbox' && (
            <InboxTab
              settings={settings}
              onChange={onChange}
              accounts={accounts}
              onSetMuted={onSetMuted}
              onSetBadgeEnabled={onSetAccountBadgeEnabled}
              onSetNotifySound={onSetNotifySound}
            />
          )}
          {tab === 'Accounts' && (
            <AccountsTab
              accounts={accounts}
              onSetAccountColor={onSetAccountColor}
              onRemoveAccount={onRemoveAccount}
              onReorderAccounts={onReorderAccounts}
            />
          )}
          {tab === 'Filters & Blocked' && (
            <FiltersTab account={accounts.find((a) => a.id === selectedAccountId) ?? accounts[0] ?? null} labels={labels} />
          )}
          {tab === 'Forwarding & POP/IMAP' && (
            <ForwardingTab account={accounts.find((a) => a.id === selectedAccountId) ?? accounts[0] ?? null} onReconnect={onReconnect} />
          )}
          {tab === 'Appearance' && <AppearanceTab settings={settings} onChange={onChange} />}
          {tab === 'App' && (
            <AppTab
              settings={settings}
              onChange={onChange}
              defaultMailApp={defaultMailApp}
              onSetDefaultMailApp={onSetDefaultMailApp}
              onCustomizeShortcuts={onCustomizeShortcuts}
            />
          )}
        </div>
        <div style={{ paddingTop: 20 }}>
          <button
            type="button"
            onClick={onBack}
            className="hover:bg-[var(--accent-soft)]!"
            style={{
              border: '1px solid var(--hairline-strong)',
              background: 'var(--surface)',
              borderRadius: 18,
              padding: '9px 24px',
              cursor: 'pointer',
              fontSize: 14,
              color: 'var(--accent)',
            }}
          >
            {t('settings.backToInbox')}
          </button>
        </div>
      </div>
    </div>
  )
}
