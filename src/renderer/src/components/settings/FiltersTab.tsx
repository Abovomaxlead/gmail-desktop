/**
 * Filters & Blocked tab of Settings: renders FiltersPanel for the active
 * account, or a placeholder when no account is selected.
 */

import type { AccountRow, LabelRow } from '../../../../shared/types'
import { useT } from '../../i18n'
import { FiltersPanel } from './FiltersPanel'
import { TabPlaceholder } from './TabPlaceholder'

// Filters & Blocked: server-backed panel (SP-T4) for the active account.
export function FiltersTab({ account, labels }: { account: AccountRow | null; labels: LabelRow[] }) {
  const t = useT()
  if (!account) return <TabPlaceholder>{t('placeholder.filters')}</TabPlaceholder>
  return <FiltersPanel accountId={account.id} accountEmail={account.email} labels={labels} />
}
