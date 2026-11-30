// Tests: Email filter rules — describes filter criteria and validates filter specs.

import { expect, test } from 'vitest'
import { t } from '../src/renderer/src/i18n'
import {
  blockFilterFor,
  filterDescribe,
  filterSpecValidate,
  isBlockFilter,
} from '../src/shared/filters'
import type { FilterRow, FilterSpec, LabelRow } from '../src/shared/types'

const labels: LabelRow[] = [
  { id: 'Label_1', name: 'Work', type: 'user', color: null, count: 0, unreadCount: 0, labelListVisibility: 'labelShow', messageListVisibility: 'show' },
  { id: 'Label_2', name: 'Receipts', type: 'user', color: null, count: 0, unreadCount: 0, labelListVisibility: 'labelShow', messageListVisibility: 'show' },
]

function filter(partial: Partial<FilterRow>): FilterRow {
  return {
    id: 'f1',
    criteria: {},
    actions: { addLabelIds: [], removeLabelIds: [] },
    ...partial,
  }
}

// --- filterDescribe: matches line ---------------------------------------

const matchCases: { name: string; filter: FilterRow; matches: string }[] = [
  { name: 'empty criteria → All mail', filter: filter({}), matches: 'All mail' },
  {
    name: 'from + has attachment',
    filter: filter({ criteria: { from: 'foo@bar.com', hasAttachment: true } }),
    matches: 'From: foo@bar.com, has attachment',
  },
  {
    name: 'all textual criteria in canonical order',
    filter: filter({
      criteria: {
        from: 'a@x.com',
        to: 'b@y.com',
        subject: 'Invoice',
        query: 'urgent',
        negatedQuery: 'newsletter',
      },
    }),
    matches:
      "From: a@x.com, To: b@y.com, Subject: Invoice, Has the words: urgent, Doesn't have: newsletter",
  },
]

for (const c of matchCases) {
  test(`filterDescribe matches: ${c.name}`, () => {
    expect(filterDescribe(c.filter, labels, t).matches).toBe(c.matches)
  })
}

// --- filterDescribe: actions line ---------------------------------------

const actionCases: { name: string; filter: FilterRow; actions: string }[] = [
  {
    name: 'skip inbox + apply user label + never spam',
    filter: filter({
      criteria: { from: 'x@y.com' },
      actions: { addLabelIds: ['Label_1'], removeLabelIds: ['INBOX', 'SPAM'] },
    }),
    actions: 'Skip Inbox, Apply label Work, Never spam',
  },
  {
    name: 'mark read + star + delete',
    filter: filter({
      actions: { addLabelIds: ['STARRED', 'TRASH'], removeLabelIds: ['UNREAD'] },
    }),
    actions: 'Mark as read, Star it, Delete it',
  },
  {
    name: 'unknown label id renders raw',
    filter: filter({ actions: { addLabelIds: ['Label_999'], removeLabelIds: [] } }),
    actions: 'Apply label Label_999',
  },
]

for (const c of actionCases) {
  test(`filterDescribe actions: ${c.name}`, () => {
    expect(filterDescribe(c.filter, labels, t).actions).toBe(c.actions)
  })
}

// --- isBlockFilter -------------------------------------------------------

const blockCases: { name: string; filter: FilterRow; result: string | null }[] = [
  {
    name: 'exact block filter → address',
    filter: filter({
      criteria: { from: 'spam@bad.com' },
      actions: { addLabelIds: ['TRASH'], removeLabelIds: [] },
    }),
    result: 'spam@bad.com',
  },
  {
    name: 'extra criterion → null',
    filter: filter({
      criteria: { from: 'spam@bad.com', subject: 'x' },
      actions: { addLabelIds: ['TRASH'], removeLabelIds: [] },
    }),
    result: null,
  },
  {
    name: 'extra action → null',
    filter: filter({
      criteria: { from: 'spam@bad.com' },
      actions: { addLabelIds: ['TRASH', 'STARRED'], removeLabelIds: [] },
    }),
    result: null,
  },
  {
    name: 'remove label present → null',
    filter: filter({
      criteria: { from: 'spam@bad.com' },
      actions: { addLabelIds: ['TRASH'], removeLabelIds: ['INBOX'] },
    }),
    result: null,
  },
  {
    name: 'not trash → null',
    filter: filter({
      criteria: { from: 'spam@bad.com' },
      actions: { addLabelIds: ['STARRED'], removeLabelIds: [] },
    }),
    result: null,
  },
  {
    name: 'no from → null',
    filter: filter({
      criteria: { subject: 'x' },
      actions: { addLabelIds: ['TRASH'], removeLabelIds: [] },
    }),
    result: null,
  },
]

for (const c of blockCases) {
  test(`isBlockFilter: ${c.name}`, () => {
    expect(isBlockFilter(c.filter)).toBe(c.result)
  })
}

// --- blockFilterFor + round-trip ----------------------------------------

test('blockFilterFor builds a from→TRASH spec', () => {
  expect(blockFilterFor('nope@x.com')).toEqual<FilterSpec>({
    criteria: { from: 'nope@x.com' },
    actions: { addLabelIds: ['TRASH'], removeLabelIds: [] },
  })
})

test('blockFilterFor round-trips through isBlockFilter', () => {
  const spec = blockFilterFor('round@trip.com')
  const row = filter({ criteria: spec.criteria, actions: spec.actions })
  expect(isBlockFilter(row)).toBe('round@trip.com')
})

// --- filterSpecValidate --------------------------------------------------

const emptyActions = { addLabelIds: [] as string[], removeLabelIds: [] as string[] }

const validateCases: { name: string; spec: FilterSpec; error: string | null }[] = [
  {
    name: 'criterion + action → valid',
    spec: { criteria: { from: 'a@b.com' }, actions: { addLabelIds: ['STARRED'], removeLabelIds: [] } },
    error: null,
  },
  {
    name: 'hasAttachment counts as a criterion',
    spec: { criteria: { hasAttachment: true }, actions: { addLabelIds: [], removeLabelIds: ['INBOX'] } },
    error: null,
  },
  {
    name: 'no criterion → invalid',
    spec: { criteria: {}, actions: { addLabelIds: ['STARRED'], removeLabelIds: [] } },
    error: 'Add at least one search criterion',
  },
  {
    name: 'no action → invalid',
    spec: { criteria: { from: 'a@b.com' }, actions: emptyActions },
    error: 'Choose at least one action',
  },
  {
    name: 'blank criterion string does not count',
    spec: { criteria: { from: '   ' }, actions: { addLabelIds: ['STARRED'], removeLabelIds: [] } },
    error: 'Add at least one search criterion',
  },
]

for (const c of validateCases) {
  test(`filterSpecValidate: ${c.name}`, () => {
    expect(filterSpecValidate(c.spec, t)).toBe(c.error)
  })
}
