/**
 * Small shared header shown atop server-backed settings tabs, stating which
 * account's server-side settings are being edited.
 */

import { useT } from '../../i18n'

// One-line header for server-backed tabs: server settings apply to the ACTIVE
// account (spec Decision 3). Exported for later tasks to render above the
// per-account settings they add.
export function ActiveAccountHeader({ email }: { email: string }) {
  const t = useT()
  return (
    <div style={{ fontSize: 13, color: 'var(--text-2)', marginBottom: 4 }}>
      {t('common.settingsFor', { email })}
    </div>
  )
}
