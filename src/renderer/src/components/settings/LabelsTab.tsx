/**
 * Labels tab of Settings: embeds the shared LabelManagerBody inline so labels
 * can be created, renamed, recolored, and deleted from within Settings.
 */

import type { LabelRow } from '../../../../shared/types'
import { LabelManagerBody } from '../LabelManager'

// Labels tab: embeds the existing label manager inline (create / rename /
// recolor / delete). The modal LabelManager keeps working from the sidebar.
export function LabelsTab({
  labels,
  onCreate,
  onRename,
  onSetColor,
  onDelete,
}: {
  labels: LabelRow[]
  onCreate: (name: string, colorBg?: string, colorText?: string) => void
  onRename: (label: LabelRow, name: string) => void
  onSetColor: (label: LabelRow, colorBg: string | null, colorText: string | null) => void
  onDelete: (label: LabelRow) => void
}) {
  return (
    <div style={{ paddingTop: 18 }}>
      <LabelManagerBody labels={labels} onCreate={onCreate} onRename={onRename} onSetColor={onSetColor} onDelete={onDelete} />
    </div>
  )
}
