/**
 * Compose "Labels" section: a scrollable checkbox list of the account's user
 * labels (system labels like Inbox/Starred are not offered — they cannot be
 * applied by messages.modify the way a compose choice needs). Controlled —
 * owns no composer state; the composer holds the selection and applies it to
 * the outbox payload after send. See Composer.tsx / sender.ts for why labels
 * can only take effect once the message exists.
 *
 * Renders INLINE inside the more-options menu rather than as a flyout beside
 * it. The flyout version was positioned `right-full` off its trigger and ran
 * outside the window; expanding in place makes that overflow structurally
 * impossible instead of something to compute around.
 */

import { useT } from '../../i18n'
import type { LabelRow } from '../../../../shared/types'
import { Check } from '../icons'

export interface LabelMenuProps {
  open: boolean
  labels: LabelRow[]
  selected: string[]
  onToggle: (id: string) => void
}

export function LabelMenu(props: LabelMenuProps) {
  const t = useT()
  if (!props.open) return null
  const userLabels = props.labels.filter((l) => l.type === 'user')
  return (
    <div className="max-h-48 overflow-y-auto border-y border-[var(--hairline)] bg-[var(--hover)]/40 py-1">
      {userLabels.length === 0 && (
        <div className="px-4 py-2 text-sm text-[var(--text-3)]">{t('composer.noLabels')}</div>
      )}
      {userLabels.map((label) => {
        const checked = props.selected.includes(label.id)
        return (
          <button
            key={label.id}
            type="button"
            onClick={() => props.onToggle(label.id)}
            className="flex w-full items-center gap-3 py-2 pl-10 pr-4 text-left text-sm text-[var(--text-1)] hover:bg-[var(--hover)]"
          >
            <span className="flex-1 truncate">{label.name}</span>
            {checked && <Check size={16} className="flex-none text-[var(--accent)]" />}
          </button>
        )
      })}
    </div>
  )
}
