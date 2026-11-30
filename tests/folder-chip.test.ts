// Tests: Folder chip labels — determines archive/remove label for each view context.

import { expect, test } from 'vitest'
import { t } from '../src/renderer/src/i18n'
import { folderChipFor } from '../src/renderer/src/lib/folderChip'
import type { LabelRow, ThreadRow } from '../src/shared/types'

function thread(labelIds: string[]): ThreadRow {
  return {
    id: 't1',
    snippet: '',
    subject: 's',
    participants: '',
    lastMessageAt: 0,
    unread: false,
    labelIds,
  }
}

const userLabel: LabelRow = { id: 'Label_1', name: 'Work', type: 'user', color: null, count: 0, unreadCount: 0, labelListVisibility: 'labelShow', messageListVisibility: 'show' }
const systemStarred: LabelRow = { id: 'STARRED', name: 'Starred', type: 'system', color: null, count: 0, unreadCount: 0, labelListVisibility: 'labelShow', messageListVisibility: 'show' }
const labels = [userLabel, systemStarred]

test('inbox view is removable (archives)', () => {
  expect(folderChipFor({ kind: 'inbox' }, thread(['INBOX']), labels, t)).toEqual({
    label: 'Inbox',
    kind: 'inbox',
  })
})

test('user label view is removable (removes that label)', () => {
  expect(
    folderChipFor({ kind: 'label', labelId: 'Label_1', labelName: 'Work' }, thread(['Label_1']), labels, t),
  ).toEqual({ label: 'Work', kind: 'label', labelId: 'Label_1' })
})

test('system label view (Starred) is not removable', () => {
  expect(
    folderChipFor({ kind: 'label', labelId: 'STARRED', labelName: 'Starred' }, thread(['STARRED']), labels, t),
  ).toEqual({ label: 'Starred', kind: 'none' })
})

test('Sent/Spam/Trash/Drafts/Archive system views are not removable', () => {
  expect(folderChipFor({ kind: 'label', labelId: 'SENT', labelName: 'Sent' }, thread(['SENT']), labels, t)).toEqual({
    label: 'Sent',
    kind: 'none',
  })
  expect(folderChipFor({ kind: 'label', labelId: 'SPAM', labelName: 'Spam' }, thread(['SPAM']), labels, t)).toEqual({
    label: 'Spam',
    kind: 'none',
  })
  expect(folderChipFor({ kind: 'label', labelId: 'TRASH', labelName: 'Trash' }, thread(['TRASH']), labels, t)).toEqual({
    label: 'Trash',
    kind: 'none',
  })
  expect(folderChipFor({ kind: 'label', labelId: 'ALL', labelName: 'All Mail' }, thread(['INBOX']), labels, t)).toEqual({
    label: 'All Mail',
    kind: 'none',
  })
  expect(folderChipFor({ kind: 'drafts' }, thread(['DRAFT']), labels, t)).toEqual({ label: 'Drafts', kind: 'none' })
})

test('snoozed view is not removable', () => {
  expect(folderChipFor({ kind: 'snoozed' }, thread(['INBOX']), labels, t)).toEqual({ label: 'Snoozed', kind: 'none' })
})

test('search view falls back to the thread own membership: inbox wins first', () => {
  expect(folderChipFor({ kind: 'search', query: 'q' }, thread(['INBOX', 'Label_1']), labels, t)).toEqual({
    label: 'Inbox',
    kind: 'inbox',
  })
})

test('search view falls back to a user label present on the thread', () => {
  expect(folderChipFor({ kind: 'search', query: 'q' }, thread(['Label_1']), labels, t)).toEqual({
    label: 'Work',
    kind: 'label',
    labelId: 'Label_1',
  })
})

test('search view falls back to a known system label present on the thread', () => {
  expect(folderChipFor({ kind: 'search', query: 'q' }, thread(['SENT']), labels, t)).toEqual({
    label: 'Sent',
    kind: 'none',
  })
})

test('search view defaults to Archive when nothing else matches', () => {
  expect(folderChipFor({ kind: 'search', query: 'q' }, thread([]), labels, t)).toEqual({
    label: 'Archive',
    kind: 'none',
  })
})
