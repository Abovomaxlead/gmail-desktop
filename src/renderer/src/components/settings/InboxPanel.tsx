/**
 * Inbox panel of Settings: list page size, auto-load-images toggle, and
 * per-account notification controls (mute, badge, sound with preview). The
 * look-and-layout choices live on the Appearance tab.
 */

import type { CSSProperties, ReactNode } from 'react'
import type { PageSize, Settings } from '../../../../shared/settings'
import type { AccountRow } from '../../../../shared/types'
import { NOTIFY_SOUND_IDS, type NotifySoundId } from '../../../../shared/sound'
import { useT } from '../../i18n'
import { playSound } from '../../lib/sound'

// Inbox panel (Settings-Parity Task 5): reading pane, page size, and
// per-account notifications (mute / badge / sound). The undo-send window
// lives on the General tab with the other send behaviors (Decision 8).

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
          transition: 'left .14s, right .14s',
        }}
      />
    </button>
  )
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
}

function Row({ title, description, control }: { title: string; description: string; control: ReactNode }) {
  return (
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
        <div style={{ fontSize: 14, color: 'var(--text-1)' }}>{title}</div>
        <div style={{ fontSize: 13, color: 'var(--text-2)', marginTop: 2 }}>{description}</div>
      </div>
      {control}
    </div>
  )
}

const PAGE_SIZES: PageSize[] = [25, 50, 100]

function nameFromEmail(email: string): string {
  return email.split('@')[0] ?? email
}

export function InboxPanel({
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
  const t = useT()
  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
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
        {t('inbox.heading')}
      </div>

      <Row
        title={t('inbox.pageSize.title')}
        description={t('inbox.pageSize.desc')}
        control={
          <select
            value={settings.pageSize}
            onChange={(e) => onChange({ pageSize: Number(e.target.value) as PageSize })}
            aria-label={t('inbox.pageSize.title')}
            style={selectStyle}
          >
            {PAGE_SIZES.map((n) => (
              <option key={n} value={n}>
                {n}
              </option>
            ))}
          </select>
        }
      />

      <Row
        title={t('inbox.autoLoadImages.title')}
        description={t('inbox.autoLoadImages.desc')}
        control={
          <Toggle
            on={settings.autoLoadImages}
            onToggle={() => onChange({ autoLoadImages: !settings.autoLoadImages })}
            label={t('inbox.autoLoadImages.title')}
          />
        }
      />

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
        {t('inbox.notificationsByAccount')}
      </div>
      {accounts.map((a) => (
        <div
          key={a.id}
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 16,
            padding: '14px 0',
            borderTop: '1px solid var(--hairline)',
          }}
        >
          <div style={{ minWidth: 0 }}>
            <div style={{ fontSize: 14, color: 'var(--text-1)' }}>{nameFromEmail(a.email)}</div>
            <div
              style={{
                fontSize: 13,
                color: 'var(--text-2)',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
            >
              {a.email}
            </div>
          </div>
          <div style={{ display: 'flex', flex: 'none', alignItems: 'center', gap: 16 }}>
            <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 13, color: 'var(--text-2)' }}>
              {t('inbox.mute')}
              <input
                type="checkbox"
                aria-label={t('inbox.muteFor', { email: a.email })}
                checked={a.notificationsMuted}
                onChange={(e) => onSetMuted(a.id, e.target.checked)}
              />
            </label>
            <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 13, color: 'var(--text-2)' }}>
              {t('inbox.badge')}
              <input
                type="checkbox"
                aria-label={t('inbox.badgeFor', { email: a.email })}
                checked={a.badgeEnabled}
                onChange={(e) => onSetBadgeEnabled(a.id, e.target.checked)}
              />
            </label>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              <select
                aria-label={t('inbox.soundFor', { email: a.email })}
                value={a.notifySound}
                onChange={(e) => onSetNotifySound(a.id, e.target.value as NotifySoundId)}
                style={selectStyle}
              >
                {NOTIFY_SOUND_IDS.map((id) => (
                  <option key={id} value={id}>
                    {t(`sound.${id}`)}
                  </option>
                ))}
              </select>
              <button
                type="button"
                aria-label={t('inbox.soundPreview')}
                title={t('inbox.soundPreview')}
                onClick={() => playSound(a.notifySound)}
                disabled={a.notifySound === 'none'}
                style={{
                  flex: 'none',
                  border: '1px solid var(--hairline-strong)',
                  borderRadius: 8,
                  background: 'var(--surface)',
                  color: a.notifySound === 'none' ? 'var(--text-2)' : 'var(--text-1)',
                  cursor: a.notifySound === 'none' ? 'default' : 'pointer',
                  padding: '6px 10px',
                  fontSize: 13,
                }}
              >
                ▶
              </button>
            </div>
          </div>
        </div>
      ))}
    </div>
  )
}
