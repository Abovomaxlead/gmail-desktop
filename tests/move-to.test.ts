// Tests: Move-to dialog — label suggestions and filtering.

import { expect, test } from 'vitest'
import { t } from '../src/renderer/src/i18n'
import { filterTargets, moveToTargets, stepActiveIndex, type MoveTarget } from '../src/renderer/src/lib/moveTo'
import type { LabelRow, ThreadRow } from '../src/shared/types'

function label(id: string, name: string, type: 'user' | 'system'): LabelRow {
  return { id, name, type, color: null, count: 0, unreadCount: 0, labelListVisibility: 'labelShow', messageListVisibility: 'show' }
}
const labels: LabelRow[] = [
  label('Label_1', 'Receipts', 'user'),
  label('Label_2', 'Travel', 'user'),
  label('STARRED', 'Starred', 'system'),
]
function thread(labelIds: string[]): ThreadRow {
  return { id: 't1', snippet: '', subject: 's', participants: '', lastMessageAt: 1, unread: false, labelIds }
}

test('an inbox thread is offered user labels, spam and trash — not the inbox itself', () => {
  const targets = moveToTargets(thread(['INBOX']), labels, t)
  expect(targets.map((tg) => tg.id)).toEqual(['Label_1', 'Label_2', 'SPAM', 'TRASH'])
  expect(targets.map((tg) => tg.kind)).toEqual(['label', 'label', 'spam', 'trash'])
})

test('an archived thread is offered the inbox first, with its localized name', () => {
  const targets = moveToTargets(thread([]), labels, t)
  expect(targets[0]).toEqual({ id: 'INBOX', name: t('folder.inbox'), kind: 'inbox' })
})

test('labels the thread already carries and system labels are never offered', () => {
  const ids = moveToTargets(thread(['INBOX', 'Label_1']), labels, t).map((tg) => tg.id)
  expect(ids).not.toContain('Label_1')
  expect(ids).not.toContain('STARRED')
  expect(ids).toContain('Label_2')
})

test('spam and trash use localized names and drop off when already applied', () => {
  const targets = moveToTargets(thread(['INBOX']), labels, t)
  expect(targets.find((tg) => tg.kind === 'spam')!.name).toBe(t('folder.spam'))
  expect(targets.find((tg) => tg.kind === 'trash')!.name).toBe(t('folder.trash'))
  const trashed = moveToTargets(thread(['TRASH', 'SPAM']), labels, t).map((tg) => tg.kind)
  expect(trashed).not.toContain('trash')
  expect(trashed).not.toContain('spam')
})

test('filterTargets is a trimmed, case-insensitive substring match; empty query passes through', () => {
  const targets = moveToTargets(thread(['INBOX']), labels, t)
  expect(filterTargets(targets, '')).toEqual(targets)
  expect(filterTargets(targets, '  rece ')).toEqual([targets[0]])
  expect(filterTargets(targets, 'TRAV').map((tg) => tg.id)).toEqual(['Label_2'])
  expect(filterTargets(targets, 'zzz')).toEqual([])
})

test('stepActiveIndex clamps at both ends and survives an empty list', () => {
  expect(stepActiveIndex(3, 0, 1)).toBe(1)
  expect(stepActiveIndex(3, 2, 1)).toBe(2)
  expect(stepActiveIndex(3, 0, -1)).toBe(0)
  expect(stepActiveIndex(0, 0, 1)).toBe(0)
})

// The component renders exactly what these helpers return, so the target set
// above is also the menu's content contract.
const _typecheckOnly: MoveTarget = { id: 'INBOX', name: 'Inbox', kind: 'inbox' }
void _typecheckOnly
