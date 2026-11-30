/**
 * Pure helpers for the Filters & Blocked tab: rendering a Gmail filter as two
 * human-readable lines ("Matches:" / "Do this:"), the block-address ⇄ filter
 * equivalence (a block is a from-only filter that trashes mail), and filter
 * spec validation. No IO — the renderer feeds these FilterRows fetched over
 * IPC and the app's LabelRows.
 */
import type { FilterRow, FilterSpec, LabelRow } from './types'

// Threaded-in translator. Typed locally (not imported from the renderer's i18n)
// so this shared module stays free of any renderer dependency; the renderer
// passes its `t` and tests pass the en translator.
type Translate = (key: string, vars?: Record<string, string | number>) => string

// Gmail system label ids the curated action set maps to.
export const SYS = {
  INBOX: 'INBOX',
  UNREAD: 'UNREAD',
  STARRED: 'STARRED',
  TRASH: 'TRASH',
  SPAM: 'SPAM',
} as const

function labelName(id: string, labels: LabelRow[]): string {
  return labels.find((l) => l.id === id)?.name ?? id
}

function nonEmpty(v: string | undefined): boolean {
  return typeof v === 'string' && v.trim() !== ''
}

// The "Matches:" line — criteria in a fixed canonical order, comma-joined.
// Empty criteria render as "All mail".
export function describeMatches(filter: FilterRow, t: Translate): string {
  const c = filter.criteria
  const parts: string[] = []
  if (nonEmpty(c.from)) parts.push(t('filter.matchFrom', { value: c.from as string }))
  if (nonEmpty(c.to)) parts.push(t('filter.matchTo', { value: c.to as string }))
  if (nonEmpty(c.subject)) parts.push(t('filter.matchSubject', { value: c.subject as string }))
  if (nonEmpty(c.query)) parts.push(t('filter.matchHasWords', { value: c.query as string }))
  if (nonEmpty(c.negatedQuery)) parts.push(t('filter.matchDoesntHave', { value: c.negatedQuery as string }))
  if (c.hasAttachment) parts.push(t('filter.matchHasAttachment'))
  return parts.length ? parts.join(', ') : t('filter.allMail')
}

// The "Do this:" line — curated actions in canonical order; any other add/
// remove label renders as Apply/Remove label <name>, unknown ids raw.
export function describeActions(filter: FilterRow, labels: LabelRow[], t: Translate): string {
  const add = filter.actions.addLabelIds
  const remove = filter.actions.removeLabelIds
  const parts: string[] = []
  if (remove.includes(SYS.INBOX)) parts.push(t('filter.skipInbox'))
  if (remove.includes(SYS.UNREAD)) parts.push(t('filter.markRead'))
  if (add.includes(SYS.STARRED)) parts.push(t('filter.star'))
  for (const id of add) {
    if (id === SYS.STARRED || id === SYS.TRASH) continue
    parts.push(t('filter.applyLabel', { name: labelName(id, labels) }))
  }
  if (add.includes(SYS.TRASH)) parts.push(t('filter.delete'))
  if (remove.includes(SYS.SPAM)) parts.push(t('filter.neverSpam'))
  for (const id of remove) {
    if (id === SYS.INBOX || id === SYS.UNREAD || id === SYS.SPAM) continue
    parts.push(t('filter.removeLabel', { name: labelName(id, labels) }))
  }
  return parts.join(', ')
}

export function filterDescribe(
  filter: FilterRow,
  labels: LabelRow[],
  t: Translate,
): { matches: string; actions: string } {
  return { matches: describeMatches(filter, t), actions: describeActions(filter, labels, t) }
}

// A block filter is EXACTLY {criteria.from: addr} + {addLabelIds:[TRASH]} with
// no other criteria and no other actions. Order-insensitive on the (single-
// element) addLabelIds. Returns the blocked address, else null.
export function isBlockFilter(filter: FilterRow): string | null {
  const c = filter.criteria
  const from = c.from
  if (!nonEmpty(from)) return null
  const onlyFrom =
    c.to === undefined &&
    c.subject === undefined &&
    c.query === undefined &&
    c.negatedQuery === undefined &&
    c.hasAttachment === undefined
  if (!onlyFrom) return null
  const { addLabelIds, removeLabelIds } = filter.actions
  if (removeLabelIds.length !== 0) return null
  if (addLabelIds.length !== 1 || addLabelIds[0] !== SYS.TRASH) return null
  return from as string
}

// The inverse: the filter spec that blocks an address (send it to Trash).
export function blockFilterFor(addr: string): FilterSpec {
  return { criteria: { from: addr }, actions: { addLabelIds: [SYS.TRASH], removeLabelIds: [] } }
}

// A creatable filter needs at least one criterion AND at least one action.
// Returns an error message when invalid, else null.
export function filterSpecValidate(spec: FilterSpec, t: Translate): string | null {
  const c = spec.criteria
  const hasCriterion =
    nonEmpty(c.from) ||
    nonEmpty(c.to) ||
    nonEmpty(c.subject) ||
    nonEmpty(c.query) ||
    nonEmpty(c.negatedQuery) ||
    c.hasAttachment === true
  if (!hasCriterion) return t('filter.needCriterion')
  const hasAction = spec.actions.addLabelIds.length > 0 || spec.actions.removeLabelIds.length > 0
  if (!hasAction) return t('filter.needAction')
  return null
}
