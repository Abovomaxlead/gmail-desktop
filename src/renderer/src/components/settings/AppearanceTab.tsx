/**
 * Appearance tab of Settings ("Weergave"): the home for every look-and-layout
 * choice — UI scale, theme, accent, list density, reading-pane position, list
 * and sidebar width, reader width, attachment placement, sidebar density, and
 * which system folders show in the sidebar. Each layout choice carries a small
 * schematic preview.
 */

import {
  ACCENT_COLORS,
  type AttachmentsPosition,
  type Density,
  type InboxType,
  type PaneLayout,
  type PanelWidth,
  type ReaderWidth,
  type Settings,
  type UiScale,
} from '../../../../shared/settings'
import type { ThemeSetting } from '../../../../shared/theme'
import { useT } from '../../i18n'
import { ACCENT_ORDER, Row, SectionHeading, selectStyle } from './primitives'
import { SYSTEM_VIEWS } from '../Sidebar'
import {
  AttachmentsPositionPreview,
  DensityPreview,
  InboxTypePreview,
  ListWidthPreview,
  PanePreview,
  PreviewRadioGroup,
  ReaderWidthPreview,
  Segmented,
  SidebarWidthPreview,
  type PreviewOption,
} from './LayoutControls'

export function AppearanceTab({
  settings,
  onChange,
}: {
  settings: Settings
  onChange: (partial: Partial<Settings>) => void
}) {
  const t = useT()

  const uiScales: { value: UiScale; label: string }[] = [90, 100, 110, 125].map((v) => ({ value: v as UiScale, label: `${v}%` }))
  const densityOpts = (): PreviewOption<Density>[] => [
    { value: 'comfortable', label: t('appearance.density.comfortable'), preview: <DensityPreview mode="comfortable" /> },
    { value: 'compact', label: t('appearance.density.compact'), preview: <DensityPreview mode="compact" /> },
  ]
  const paneOpts: PreviewOption<PaneLayout>[] = [
    { value: 'right', label: t('inbox.pane.right'), preview: <PanePreview layout="right" /> },
    { value: 'bottom', label: t('inbox.pane.bottom'), preview: <PanePreview layout="bottom" /> },
    { value: 'off', label: t('inbox.pane.off'), preview: <PanePreview layout="off" /> },
  ]
  const widthOpts = (make: (w: PanelWidth) => PreviewOption<PanelWidth>['preview']): PreviewOption<PanelWidth>[] =>
    (['narrow', 'normal', 'wide'] as PanelWidth[]).map((w) => ({ value: w, label: t(`width.${w}`), preview: make(w) }))
  const readerOpts: PreviewOption<ReaderWidth>[] = [
    { value: 'comfortable', label: t('inbox.readerWidth.comfortable'), preview: <ReaderWidthPreview mode="comfortable" /> },
    { value: 'full', label: t('inbox.readerWidth.full'), preview: <ReaderWidthPreview mode="full" /> },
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
    <>
      <SectionHeading>{t('appearance.section.interface')}</SectionHeading>
      <Row
        title={t('appearance.uiScale.title')}
        description={t('appearance.uiScale.desc')}
        control={
          <Segmented
            ariaLabel={t('appearance.uiScale.title')}
            value={settings.uiScale}
            options={uiScales}
            onChange={(uiScale) => onChange({ uiScale })}
          />
        }
      />
      <Row
        title={t('appearance.theme.title')}
        description={t('appearance.theme.desc')}
        control={
          <select
            value={settings.theme}
            onChange={(e) => onChange({ theme: e.target.value as ThemeSetting })}
            aria-label={t('appearance.theme.title')}
            style={selectStyle()}
          >
            <option value="system">{t('appearance.theme.system')}</option>
            <option value="light">{t('appearance.theme.light')}</option>
            <option value="dark">{t('appearance.theme.dark')}</option>
          </select>
        }
      />
      <Row
        title={t('appearance.accent.title')}
        description={t('appearance.accent.desc')}
        control={
          <div style={{ display: 'flex', gap: 12, flex: 'none' }}>
            {ACCENT_ORDER.map((c) => {
              const active = settings.accent === c.name
              const label = t(c.labelKey)
              return (
                <button
                  key={c.name}
                  type="button"
                  title={label}
                  aria-label={label}
                  aria-pressed={active}
                  onClick={() => onChange({ accent: c.name })}
                  style={{
                    width: 30,
                    height: 30,
                    borderRadius: '50%',
                    cursor: 'pointer',
                    background: ACCENT_COLORS[c.name],
                    border: `2px solid ${active ? 'var(--text-1)' : 'transparent'}`,
                    boxShadow: 'inset 0 0 0 2px var(--surface)',
                  }}
                />
              )
            })}
          </div>
        }
      />

      <SectionHeading>{t('appearance.section.layout')}</SectionHeading>
      <Row
        title={t('appearance.density.title')}
        description={t('appearance.density.desc')}
        control={
          <PreviewRadioGroup
            ariaLabel={t('appearance.density.title')}
            value={settings.density}
            options={densityOpts()}
            onChange={(density) => onChange({ density })}
          />
        }
      />
      <Row
        title={t('inbox.readingPane.title')}
        description={t('inbox.readingPane.desc')}
        control={
          <PreviewRadioGroup
            ariaLabel={t('inbox.readingPane.title')}
            value={settings.paneLayout}
            options={paneOpts}
            onChange={(paneLayout) => onChange({ paneLayout })}
          />
        }
      />
      <Row
        title={t('inbox.listWidth.title')}
        description={t('inbox.listWidth.desc')}
        control={
          <PreviewRadioGroup
            ariaLabel={t('inbox.listWidth.title')}
            value={settings.listWidth}
            options={widthOpts((w) => <ListWidthPreview width={w} />)}
            onChange={(listWidth) => onChange({ listWidth })}
          />
        }
      />
      <Row
        title={t('inbox.sidebarWidth.title')}
        description={t('inbox.sidebarWidth.desc')}
        control={
          <PreviewRadioGroup
            ariaLabel={t('inbox.sidebarWidth.title')}
            value={settings.sidebarWidth}
            options={widthOpts((w) => <SidebarWidthPreview width={w} />)}
            onChange={(sidebarWidth) => onChange({ sidebarWidth })}
          />
        }
      />
      <Row
        title={t('inbox.readerWidth.title')}
        description={t('inbox.readerWidth.desc')}
        control={
          <PreviewRadioGroup
            ariaLabel={t('inbox.readerWidth.title')}
            value={settings.readerWidth}
            options={readerOpts}
            onChange={(readerWidth) => onChange({ readerWidth })}
          />
        }
      />
      <Row
        title={t('inbox.attachmentsPosition.title')}
        description={t('inbox.attachmentsPosition.desc')}
        control={
          <PreviewRadioGroup
            ariaLabel={t('inbox.attachmentsPosition.title')}
            value={settings.attachmentsPosition}
            options={attachOpts}
            onChange={(attachmentsPosition) => onChange({ attachmentsPosition })}
          />
        }
      />
      <Row
        title={t('inbox.sidebarDensity.title')}
        description={t('inbox.sidebarDensity.desc')}
        control={
          <PreviewRadioGroup
            ariaLabel={t('inbox.sidebarDensity.title')}
            value={settings.sidebarDensity}
            options={densityOpts()}
            onChange={(sidebarDensity) => onChange({ sidebarDensity })}
          />
        }
      />

      <SectionHeading>{t('appearance.section.inbox')}</SectionHeading>
      <Row
        title={t('inboxType.title')}
        description={t('inboxType.desc')}
        control={
          <PreviewRadioGroup
            ariaLabel={t('inboxType.title')}
            value={settings.inboxType}
            options={inboxTypeOpts}
            onChange={(inboxType) => onChange({ inboxType })}
          />
        }
      />

      <SectionHeading>{t('appearance.section.folders')}</SectionHeading>
      <Row
        stack
        title={t('inbox.systemFolders.title')}
        description={t('inbox.systemFolders.desc')}
        control={
          <div style={{ border: '1px solid var(--hairline)', borderRadius: 10, padding: 6 }}>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '2px 8px' }}>
              {SYSTEM_VIEWS.map((s) => {
                const visible = !settings.hiddenSystemViews.includes(s.key)
                return (
                  <label
                    key={s.key}
                    style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '8px 10px', borderRadius: 8, cursor: 'pointer' }}
                  >
                    <input
                      type="checkbox"
                      checked={visible}
                      aria-label={t(s.titleKey)}
                      onChange={(e) => {
                        const next = e.target.checked
                          ? settings.hiddenSystemViews.filter((k) => k !== s.key)
                          : [...settings.hiddenSystemViews, s.key]
                        onChange({ hiddenSystemViews: next })
                      }}
                      style={{ width: 16, height: 16, accentColor: 'var(--accent)', flex: 'none', margin: 0 }}
                    />
                    <span style={{ fontSize: 13.5, color: visible ? 'var(--text-1)' : 'var(--text-3)' }}>{t(s.titleKey)}</span>
                  </label>
                )
              })}
            </div>
          </div>
        }
      />
    </>
  )
}
