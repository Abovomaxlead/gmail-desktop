// Tests: Refresh kind — determining sync strategy by view type.

import { expect, test } from 'vitest'
import { refreshKindFor } from '../src/renderer/src/lib/refreshKind'
import type { LabelRow } from '../src/shared/types'

const userLabel: LabelRow = { id: 'Label_1', name: 'Work', type: 'user', color: null, count: 0, unreadCount: 0, labelListVisibility: 'labelShow', messageListVisibility: 'show' }
const systemStarred: LabelRow = { id: 'STARRED', name: 'Starred', type: 'system', color: null, count: 0, unreadCount: 0, labelListVisibility: 'labelShow', messageListVisibility: 'show' }
const labels = [userLabel, systemStarred]

// Table-driven: mirrors the gate selectView already applies (App.tsx
// ~452-454) — user labels and SPAM/TRASH are real Gmail label ids and get a
// remote refreshLabel; INBOX gets refreshInbox; every other view (synthetic
// ARCHIVE/ALL, other system labels like STARRED/SENT, search, drafts,
// snoozed) is a local-only reload since there's no matching Gmail label id
// to refresh against.
const cases: Array<[string, Parameters<typeof refreshKindFor>[0], 'inbox' | 'label' | 'local']> = [
  ['inbox view', { kind: 'inbox' }, 'inbox'],
  ['user label view', { kind: 'label', labelId: 'Label_1', labelName: 'Work' }, 'label'],
  ['SPAM system label view', { kind: 'label', labelId: 'SPAM', labelName: 'Spam' }, 'label'],
  ['TRASH system label view', { kind: 'label', labelId: 'TRASH', labelName: 'Trash' }, 'label'],
  ['synthetic ARCHIVE view', { kind: 'label', labelId: 'ARCHIVE', labelName: 'Archive' }, 'local'],
  ['synthetic ALL view', { kind: 'label', labelId: 'ALL', labelName: 'All Mail' }, 'local'],
  ['STARRED system label view (not user, not SPAM/TRASH)', { kind: 'label', labelId: 'STARRED', labelName: 'Starred' }, 'local'],
  ['SENT system label view', { kind: 'label', labelId: 'SENT', labelName: 'Sent' }, 'local'],
  ['search view', { kind: 'search', query: 'q' }, 'local'],
  ['drafts view', { kind: 'drafts' }, 'local'],
  ['snoozed view', { kind: 'snoozed' }, 'local'],
  ['settings view', { kind: 'settings' }, 'local'],
]

test.each(cases)('%s', (_name, view, expected) => {
  expect(refreshKindFor(view, labels)).toBe(expected)
})
