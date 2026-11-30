/**
 * Thread-list multi-select logic: toggle/range selection reducer plus
 * bulk "select where" helpers (all/none/read/unread) for the star-select
 * shortcuts. Pure state transitions — the component owns the actual
 * Set<threadId>/anchorId state and calls into these on user interaction.
 */

/**
 * Pure selection reducer for the thread list's file-manager multi-select.
 *
 * The list keeps a `Set<threadId>` of selected rows plus an `anchorId` (the last
 * row the user explicitly toggled/ctrl-clicked). A plain toggle moves the anchor;
 * a shift-range re-selects `anchor..target` in the current visible order without
 * moving the anchor, so successive shift-clicks re-range from the same origin.
 *
 * Ranges are purely *additive*: every id between anchor and target (inclusive)
 * becomes selected and nothing outside the range is touched (Gmail semantics).
 */
export interface NextSelectionInput {
  /** Thread ids in the current visible list order (flattened across date groups). */
  orderedIds: string[]
  /** Current selection; never mutated. */
  selected: ReadonlySet<string>
  /** The last explicitly toggled/ctrl-clicked row, or null when none. */
  anchorId: string | null
  /** The row the user just acted on. */
  targetId: string
  mode: 'toggle' | 'range'
}

export interface NextSelectionResult {
  selected: Set<string>
  anchorId: string | null
}

function toggle(selected: ReadonlySet<string>, targetId: string): NextSelectionResult {
  const next = new Set(selected)
  if (next.has(targetId)) next.delete(targetId)
  else next.add(targetId)
  // A plain toggle/ctrl-click always (re)sets the anchor to the acted-on row.
  return { selected: next, anchorId: targetId }
}

export function nextSelection(input: NextSelectionInput): NextSelectionResult {
  const { orderedIds, selected, anchorId, targetId, mode } = input

  if (mode === 'toggle') return toggle(selected, targetId)

  // range: select anchor..target inclusive, additively, without moving the anchor.
  const anchorIdx = anchorId === null ? -1 : orderedIds.indexOf(anchorId)
  const targetIdx = orderedIds.indexOf(targetId)
  // No anchor, or the anchor/target fell off the current page: there is no range
  // to draw, so degrade to a plain toggle (which also establishes the anchor).
  if (anchorIdx === -1 || targetIdx === -1) return toggle(selected, targetId)

  const lo = Math.min(anchorIdx, targetIdx)
  const hi = Math.max(anchorIdx, targetIdx)
  const next = new Set(selected)
  for (let i = lo; i <= hi; i++) next.add(orderedIds[i])
  return { selected: next, anchorId }
}

/**
 * Bulk select for the star-select shortcuts (* then a/n/r/u; Ctrl+A): the
 * whole visible page, none of it, or its read/unread rows. Pure — the caller
 * (App) passes the current page's rows and stores the returned set.
 */
export type SelectFilter = 'all' | 'none' | 'read' | 'unread'

export function selectWhere(threads: readonly { id: string; unread: boolean }[], filter: SelectFilter): Set<string> {
  switch (filter) {
    case 'all':
      return new Set(threads.map((t) => t.id))
    case 'none':
      return new Set()
    case 'read':
      return new Set(threads.filter((t) => !t.unread).map((t) => t.id))
    case 'unread':
      return new Set(threads.filter((t) => t.unread).map((t) => t.id))
  }
}
