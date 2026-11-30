/**
 * App tab of Settings: the desktop app's own preferences — auto-start,
 * default mail client, notification click behavior, app language, DND/quiet
 * hours, marketing-notification filter, keyboard shortcuts, and About.
 */

import { type AppLanguage, type NotifClick, type QuietHours, type Settings, type ShortcutScheme } from '../../../../shared/settings'
import { useT } from '../../i18n'
import { AboutSection } from '../AboutSection'
import { Check } from '../icons'
import { pillButtonStyle, Row, SectionHeading, selectStyle, timeInputStyle, Toggle } from './primitives'

// App tab: this desktop app's own settings — auto-start, default mail app,
// notification click behavior, notifications (DND / quiet hours), keyboard
// shortcuts, and About & What's New. Relocated verbatim from the old flat
// settings page.

function QuietHoursControl({
  quietHours,
  onChange,
}: {
  quietHours: QuietHours
  onChange: (next: QuietHours) => void
}) {
  const t = useT()
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 16, flex: 'none' }}>
      {quietHours.enabled && (
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <input
            type="time"
            aria-label={t('app.quietHours.start')}
            value={quietHours.start}
            onChange={(e) => onChange({ ...quietHours, start: e.target.value })}
            style={timeInputStyle}
          />
          <span style={{ fontSize: 13, color: 'var(--text-2)' }}>{t('app.quietHours.to')}</span>
          <input
            type="time"
            aria-label={t('app.quietHours.end')}
            value={quietHours.end}
            onChange={(e) => onChange({ ...quietHours, end: e.target.value })}
            style={timeInputStyle}
          />
        </div>
      )}
      <Toggle
        on={quietHours.enabled}
        onToggle={() => onChange({ ...quietHours, enabled: !quietHours.enabled })}
        label={t('app.quietHours.title')}
      />
    </div>
  )
}

export function AppTab({
  settings,
  onChange,
  defaultMailApp,
  onSetDefaultMailApp,
  onCustomizeShortcuts,
}: {
  settings: Settings
  onChange: (partial: Partial<Settings>) => void
  defaultMailApp?: boolean
  onSetDefaultMailApp?: () => void
  onCustomizeShortcuts: () => void
}) {
  const t = useT()
  return (
    <>
      <Row
        title={t('app.autoStart.title')}
        description={t('app.autoStart.desc')}
        control={
          <Toggle
            on={settings.autoStart}
            onToggle={() => onChange({ autoStart: !settings.autoStart })}
            label={t('app.autoStart.title')}
          />
        }
      />
      <Row
        title={t('app.defaultMail.title')}
        description={t('app.defaultMail.desc')}
        control={
          <button
            type="button"
            disabled={!!defaultMailApp}
            onClick={onSetDefaultMailApp}
            style={{ flex: 'none', display: 'inline-flex', alignItems: 'center', gap: 6, ...pillButtonStyle(!!defaultMailApp) }}
          >
            {defaultMailApp ? (
              <>
                {t('app.defaultMail.default')} <Check size={14} />
              </>
            ) : (
              t('app.defaultMail.setDefault')
            )}
          </button>
        }
      />
      <Row
        title={t('app.notifClick.title')}
        description={t('app.notifClick.desc')}
        control={
          <select
            value={settings.notifClick}
            onChange={(e) => onChange({ notifClick: e.target.value as NotifClick })}
            style={selectStyle()}
          >
            <option value="open">{t('app.notifClick.open')}</option>
            <option value="focus">{t('app.notifClick.focus')}</option>
          </select>
        }
      />
      <Row
        title={t('app.language.title')}
        description={t('app.language.desc')}
        control={
          <select
            value={settings.appLanguage}
            onChange={(e) => onChange({ appLanguage: e.target.value as AppLanguage })}
            aria-label={t('app.language.title')}
            style={selectStyle()}
          >
            <option value="en">{t('app.language.en')}</option>
            <option value="nl">{t('app.language.nl')}</option>
          </select>
        }
      />
      <SectionHeading>{t('app.notifications')}</SectionHeading>
      <Row
        title={t('app.dnd.title')}
        description={t('app.dnd.desc')}
        control={<Toggle on={settings.dnd} onToggle={() => onChange({ dnd: !settings.dnd })} label={t('app.dnd.label')} />}
      />
      <Row
        title={t('app.quietHours.title')}
        description={t('app.quietHours.desc')}
        control={
          <QuietHoursControl
            quietHours={settings.quietHours}
            onChange={(quietHours) => onChange({ quietHours })}
          />
        }
      />
      <Row
        title={t('app.notifyMarketing.title')}
        description={t('app.notifyMarketing.desc')}
        control={
          <Toggle
            on={settings.notifyMarketing}
            onToggle={() => onChange({ notifyMarketing: !settings.notifyMarketing })}
            label={t('app.notifyMarketing.title')}
          />
        }
      />
      <Row
        title={t('app.shortcuts.title')}
        description={t('app.shortcuts.desc')}
        control={<Toggle on={settings.shortcuts} onToggle={() => onChange({ shortcuts: !settings.shortcuts })} label={t('app.shortcuts.title')} />}
      />
      <Row
        title={t('app.scheme.title')}
        description={t('app.scheme.desc')}
        control={
          <select
            value={settings.shortcutScheme}
            onChange={(e) => onChange({ shortcutScheme: e.target.value as ShortcutScheme })}
            aria-label={t('app.scheme.title')}
            style={selectStyle()}
          >
            <option value="gmail">{t('app.scheme.gmail')}</option>
            <option value="outlook">{t('app.scheme.outlook')}</option>
          </select>
        }
      />
      <Row
        title={t('app.customizeShortcuts.title')}
        description={t('app.customizeShortcuts.desc')}
        control={
          <button type="button" onClick={onCustomizeShortcuts} style={selectStyle()}>
            {t('app.customizeShortcuts.button')}
          </button>
        }
      />
      <AboutSection />
    </>
  )
}
