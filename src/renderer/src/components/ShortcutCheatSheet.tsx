/**
 * Modal overlay listing every keyboard shortcut binding for the active
 * scheme (Gmail/Outlook), grouped by category, generated directly from the
 * shared binding table plus any user overrides so it never drifts from the
 * real bindings.
 */

import { useEffect } from 'react'
import type { ShortcutScheme } from '../../../shared/settings'
import type { SchemeOverrides } from '../../../shared/shortcuts'
import { useT } from '../i18n'
import { applyOverrides, bindingsForScheme, cheatSheetGroups, type ShortcutPlatform } from '../lib/shortcuts'

// Modal listing the ACTIVE scheme's bindings, generated straight from the
// binding table (single source of truth — a new binding shows up here for
// free). Owns Escape via capture phase + stopPropagation (same pattern as
// ThreadReader's LabelsMenu) so App's bubble-phase shortcut router never sees
// the keystroke and can't also close the open thread on the same press.
export function ShortcutCheatSheet({
  scheme,
  platform,
  overrides,
  onClose,
}: {
  scheme: ShortcutScheme
  platform: ShortcutPlatform
  overrides: SchemeOverrides
  onClose: () => void
}) {
  const t = useT()

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      e.stopPropagation()
      onClose()
    }
    document.addEventListener('keydown', onKeyDown, { capture: true })
    return () => document.removeEventListener('keydown', onKeyDown, { capture: true })
  }, [onClose])

  const groups = cheatSheetGroups(applyOverrides(bindingsForScheme(scheme), overrides), platform, t)

  return (
    <div className="fixed inset-0 z-30 grid place-items-center bg-black/40" onClick={onClose}>
      <div
        role="dialog"
        aria-label={t('shortcuts.sheet.title')}
        onClick={(e) => e.stopPropagation()}
        className="max-h-[80vh] w-[560px] overflow-y-auto rounded-2xl p-6"
        style={{ background: 'var(--surface-raised)', color: 'var(--text-1)', boxShadow: '0 8px 28px rgba(0,0,0,.35)' }}
      >
        <div className="mb-4 flex items-center justify-between">
          <h2 style={{ fontSize: 16, fontWeight: 600 }}>{t('shortcuts.sheet.title')}</h2>
          <button
            type="button"
            aria-label={t('common.close')}
            onClick={onClose}
            className="rounded-full px-2 py-1 text-[var(--text-2)] hover:bg-[var(--hover)]"
          >
            ✕
          </button>
        </div>
        {groups.map((g) => (
          <div key={g.group} className="mb-4">
            <div style={{ fontSize: 12, fontWeight: 600, color: 'var(--text-2)', textTransform: 'uppercase', letterSpacing: '.04em', marginBottom: 6 }}>
              {t(g.labelKey)}
            </div>
            {g.rows.map((row) => (
              <div key={row.descKey} className="flex items-center justify-between py-1.5" style={{ borderTop: '1px solid var(--hairline)' }}>
                <span style={{ fontSize: 13 }}>{t(row.descKey)}</span>
                <kbd
                  style={{
                    fontSize: 12,
                    fontFamily: 'inherit',
                    color: 'var(--text-2)',
                    background: 'var(--hover)',
                    borderRadius: 6,
                    padding: '2px 8px',
                  }}
                >
                  {row.keys}
                </kbd>
              </div>
            ))}
          </div>
        ))}
      </div>
    </div>
  )
}
