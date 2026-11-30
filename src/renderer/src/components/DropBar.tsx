/**
 * Floating top-center drop-target bar shown while a thread or label is being
 * dragged across accounts. Renders one card per non-active account so
 * dropping a dragged thread/label copies it to that account.
 */

import { useState } from 'react'
import type { AccountRow } from '../../../shared/types'
import { dropTargets } from '../lib/dropTargets'
import { useT } from '../i18n'
import { THREAD_TRANSFER_TYPE } from './AccountSwitcher'
import { LABEL_TRANSFER_TYPE, parseLabelDrag, type LabelDragPayload } from '../lib/labelDrag'

function initialOf(email: string): string {
  return email.charAt(0).toUpperCase()
}

/**
 * Cross-account copy target bar, shown at top-center while a thread is being
 * dragged (App gates on draggingThread && accounts.length > 1). It surfaces
 * one big drop card per non-active account so the copy-to-another-account
 * gesture is discoverable and easy to hit — the old target was a 32px avatar.
 *
 * DOM drag wiring (dragover/dragleave/drop) is not exercisable under the
 * node-env test runner, so it is kept deliberately thin; the only branching
 * logic (which accounts are targets) lives in the tested `dropTargets` helper.
 */
export function DropBar({
  accounts,
  activeAccountId,
  onDropThread,
  onDropLabel,
}: {
  accounts: AccountRow[]
  activeAccountId: number | null
  onDropThread: (targetAccountId: number, payload: { accountId: number; threadId: string }) => void
  onDropLabel?: (targetAccountId: number, payload: LabelDragPayload) => void
}) {
  const t = useT()
  const [hotId, setHotId] = useState<number | null>(null)
  const targets = dropTargets(accounts, activeAccountId)
  if (targets.length === 0) return null

  const handleDrop = (targetAccountId: number) => (e: React.DragEvent) => {
    e.preventDefault()
    setHotId(null)
    const labelData = e.dataTransfer.getData(LABEL_TRANSFER_TYPE)
    if (labelData) {
      const p = parseLabelDrag(labelData)
      if (p && p.accountId !== targetAccountId) onDropLabel?.(targetAccountId, p)
      return
    }
    const data = e.dataTransfer.getData(THREAD_TRANSFER_TYPE)
    if (!data) return
    const payload = JSON.parse(data) as { accountId: number; threadId: string }
    if (payload.accountId === targetAccountId) return
    onDropThread(targetAccountId, payload)
  }

  return (
    <div
      // Gaps between cards must not flicker the cursor back to "no-drop", so
      // the bar itself preventDefaults dragover too.
      onDragOver={(e) => e.preventDefault()}
      className="menu-in fixed top-3 left-1/2 z-[80] flex -translate-x-1/2 items-center gap-2 rounded-xl border border-[var(--hairline-strong)] bg-[var(--surface)] px-3 py-2.5 shadow-lg"
    >
      <span className="mr-1 text-[13px] text-[var(--text-2)]">{t('dropBar.copyTo')}</span>
      {targets.map((a) => {
        const hot = hotId === a.id
        return (
          <div
            key={a.id}
            onDragOver={(e) => {
              e.preventDefault()
              e.dataTransfer.dropEffect = 'copy'
              setHotId(a.id)
            }}
            onDragLeave={() => setHotId((cur) => (cur === a.id ? null : cur))}
            onDrop={handleDrop(a.id)}
            className="flex cursor-copy items-center gap-2.5 rounded-lg border px-3 py-3"
            style={{
              borderColor: hot ? 'var(--accent)' : 'var(--hairline)',
              background: hot ? 'var(--accent-soft)' : 'transparent',
            }}
          >
            <span
              className="flex size-9 shrink-0 items-center justify-center rounded-full text-sm font-medium text-white"
              style={{ background: a.color ?? 'var(--accent)' }}
            >
              {initialOf(a.email)}
            </span>
            <span className="text-[13px] text-[var(--text-1)]">{a.email}</span>
          </div>
        )
      })}
    </div>
  )
}
