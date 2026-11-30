/**
 * Gmail-style "quick settings" drawer: a right-side panel that surfaces the
 * most-used appearance choices (theme, UI scale, density, reading pane,
 * attachment placement, inbox type) with the same preview controls as the
 * Appearance tab, plus a link to the full settings. State lives in the caller
 * (App); this is presentation.
 */

import type { CSSProperties } from 'react'
import type { AttachmentsPosition, Density, InboxType, PaneLayout, Settings, UiScale } from '../../../shared/settings'
import type { ThemeSetting } from '../../../shared/theme'
import { useT } from '../i18n'
import { Close } from './icons'
import {
  AttachmentsPositionPreview,
  DensityPreview,
  InboxTypePreview,
  PanePreview,
  PreviewRadioGroup,
  Segmented,
  type PreviewOption,
} from './settings/LayoutControls'

const groupLabel: CSSProperties = {
  fontSize: 11,
  fontWeight: 600,
  letterSpacing: '0.5px',
  textTransform: 'uppercase',
  color: 'var(--text-2)',
  margin: '18px 0 8px',
}

export function QuickSettings({
  open,
  onClose,
  settings,
  onChange,
  onOpenFullSettings,
}: {
  open: boolean
  onClose: () => void
  settings: Settings
  onChange: (partial: Partial<Settings>) => void
  onOpenFullSettings: () => void
}) {
  const t = useT()
  if (!open) return null

  const themeOpts: { value: ThemeSetting; label: string }[] = [
    { value: 'system', label: t('appearance.theme.system') },
    { value: 'light', label: t('appearance.theme.light') },
    { value: 'dark', label: t('appearance.theme.dark') },
  ]
  const uiScales: { value: UiScale; label: string }[] = [90, 100, 110, 125].map((v) => ({ value: v as UiScale, label: `${v}%` }))
  const densityOpts: PreviewOption<Density>[] = [
    { value: 'comfortable', label: t('appearance.density.comfortable'), preview: <DensityPreview mode="comfortable" /> },
    { value: 'compact', label: t('appearance.density.compact'), preview: <DensityPreview mode="compact" /> },
  ]
  const paneOpts: PreviewOption<PaneLayout>[] = [
    { value: 'right', label: t('inbox.pane.right'), preview: <PanePreview layout="right" /> },
    { value: 'bottom', label: t('inbox.pane.bottom'), preview: <PanePreview layout="bottom" /> },
    { value: 'off', label: t('inbox.pane.off'), preview: <PanePreview layout="off" /> },
  ]
  const attachOpts: PreviewOption<AttachmentsPosition>[] = [
    { value: 'top', label: t('inbox.attachmentsPosition.top'), preview: <AttachmentsPositionPreview position="top" /> },
    { value: 'bottom', label: t('inbox.attachmentsPosition.bottom'), preview: <AttachmentsPositionPreview position="bottom" /> },
  ]
  const inboxTypeOpts: PreviewOption<InboxType>[] = [
    { value: 'default', label: t('inboxType.default'), preview: <InboxTypePreview type="default" /> },
    { value: 'unread', label: t('inboxType.unread'), preview: <InboxTypePreview type="unread" /> },
    { value: 'starred', label: t('inboxType.starred'), preview: <InboxTypePreview type="starred" /> },
    { value: 'important', label: t('inboxType.important'), preview: <InboxTypePreview type="important" /> },
  ]

  return (
    <div
      className="fixed inset-0 z-[60] flex justify-end"
      style={{ background: 'rgba(0,0,0,0.28)' }}
      onClick={onClose}
      role="presentation"
    >
      <aside
        className="drawer-in flex h-full w-[360px] max-w-[90vw] flex-col bg-[var(--surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-label={t('quickSettings.title')}
      >
        <div className="flex items-center justify-between border-b border-[var(--hairline)] px-4 py-3">
          <b style={{ fontSize: 15 }}>{t('quickSettings.title')}</b>
          <button
            type="button"
            onClick={onClose}
            aria-label={t('common.close')}
            className="flex items-center rounded-full p-1.5 text-[var(--text-2)] hover:bg-[var(--hover)]"
          >
            <Close size={18} />
          </button>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto px-4 pb-6">
          <button
            type="button"
            onClick={onOpenFullSettings}
            className="mt-3 w-full rounded-lg border border-[var(--hairline-strong)] py-2 text-sm font-medium hover:bg-[var(--hover)]"
            style={{ color: 'var(--accent)' }}
          >
            {t('quickSettings.all')}
          </button>

          <div style={groupLabel}>{t('appearance.theme.title')}</div>
          <Segmented ariaLabel={t('appearance.theme.title')} value={settings.theme} options={themeOpts} onChange={(theme) => onChange({ theme })} />

          <div style={groupLabel}>{t('appearance.uiScale.title')}</div>
          <Segmented ariaLabel={t('appearance.uiScale.title')} value={settings.uiScale} options={uiScales} onChange={(uiScale) => onChange({ uiScale })} />

          <div style={groupLabel}>{t('appearance.density.title')}</div>
          <PreviewRadioGroup ariaLabel={t('appearance.density.title')} value={settings.density} options={densityOpts} onChange={(density) => onChange({ density })} />

          <div style={groupLabel}>{t('inbox.readingPane.title')}</div>
          <PreviewRadioGroup ariaLabel={t('inbox.readingPane.title')} value={settings.paneLayout} options={paneOpts} onChange={(paneLayout) => onChange({ paneLayout })} />

          <div style={groupLabel}>{t('inbox.attachmentsPosition.title')}</div>
          <PreviewRadioGroup
            ariaLabel={t('inbox.attachmentsPosition.title')}
            value={settings.attachmentsPosition}
            options={attachOpts}
            onChange={(attachmentsPosition) => onChange({ attachmentsPosition })}
          />

          <div style={groupLabel}>{t('inboxType.title')}</div>
          <PreviewRadioGroup ariaLabel={t('inboxType.title')} value={settings.inboxType} options={inboxTypeOpts} onChange={(inboxType) => onChange({ inboxType })} />
        </div>
      </aside>
    </div>
  )
}
