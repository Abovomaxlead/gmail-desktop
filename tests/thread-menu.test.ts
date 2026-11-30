// Tests: Thread context menu — menu item generation and callbacks.

import { describe, it, expect, vi } from 'vitest'
import { buildThreadMenu, type ThreadMenuActions, type ThreadMenuStrings } from '../src/renderer/src/lib/threadMenu'
import type { ThreadRow, LabelRow } from '../src/shared/types'

const thread: ThreadRow = {
  id: 't1', snippet: '', subject: 'Hi', participants: 'easyJet <news@easyjet.com>',
  lastMessageAt: 0, unread: true, labelIds: ['INBOX'],
}
const labels: LabelRow[] = [
  { id: 'L1', name: 'Work', type: 'user', color: null, count: 0, unreadCount: 0, labelListVisibility: 'labelShow', messageListVisibility: 'show' },
]
const strings: ThreadMenuStrings = {
  reply: 'Reply', replyAll: 'Reply all', forward: 'Forward', archive: 'Archive', trash: 'Delete',
  markRead: 'Mark as read', markUnread: 'Mark as unread',
  markImportant: 'Mark as important', markNotImportant: 'Mark as not important',
  snooze: 'Snooze', moveTo: 'Move to',
  labelAs: 'Label as', mute: 'Mute', searchFrom: 'Search emails from {sender}', noLabels: 'No labels',
}
function actions(): ThreadMenuActions {
  return {
    reply: vi.fn(), replyAll: vi.fn(), forward: vi.fn(), archive: vi.fn(), trash: vi.fn(),
    toggleRead: vi.fn(), setImportant: vi.fn(), snooze: vi.fn(), move: vi.fn(), setLabels: vi.fn(),
    mute: vi.fn(), searchFromSender: vi.fn(),
  }
}
const ids = (m: ReturnType<typeof buildThreadMenu>) => m.map((i) => ('id' in i ? i.id : i.kind))
const T = ((k: string) => k) as unknown as Parameters<typeof buildThreadMenu>[3] // TFunction stub

describe('buildThreadMenu', () => {
  it('lists the expected top-level items', () => {
    const m = buildThreadMenu(thread, labels, 0, T, actions(), strings)
    for (const id of ['reply', 'replyAll', 'forward', 'archive', 'trash', 'read', 'snooze', 'move', 'label', 'mute', 'search'])
      expect(ids(m)).toContain(id)
  })
  it('shows "Mark as read" when the thread is unread', () => {
    const m = buildThreadMenu(thread, labels, 0, T, actions(), strings)
    const read = m.find((i) => 'id' in i && i.id === 'read')
    expect(read && read.kind === 'action' && read.label).toBe('Mark as read')
  })
  it('shows "Mark as unread" when the thread is read', () => {
    const m = buildThreadMenu({ ...thread, unread: false }, labels, 0, T, actions(), strings)
    const read = m.find((i) => 'id' in i && i.id === 'read')
    expect(read && read.kind === 'action' && read.label).toBe('Mark as unread')
  })
  it('label submenu reflects applied labels and toggles via setLabels', () => {
    const a = actions()
    const m = buildThreadMenu({ ...thread, labelIds: ['INBOX', 'L1'] }, labels, 0, T, a, strings)
    const label = m.find((i) => 'id' in i && i.id === 'label')
    if (label && label.kind === 'submenu') {
      const chk = label.items[0]
      expect(chk.kind === 'check' && chk.checked).toBe(true)
      if (chk.kind === 'check') chk.onSelect()
    }
    expect(a.setLabels).toHaveBeenCalledWith([], ['L1']) // was applied -> remove
  })
  it('search-from-sender interpolates the sender and calls the action with the email', () => {
    const a = actions()
    const m = buildThreadMenu(thread, labels, 0, T, a, strings)
    const search = m.find((i) => 'id' in i && i.id === 'search')
    if (search && search.kind === 'action') {
      expect(search.label).toBe('Search emails from news@easyjet.com')
      search.onSelect()
    }
    expect(a.searchFromSender).toHaveBeenCalledWith('news@easyjet.com')
  })
})

describe('buildThreadMenu importance', () => {
  it('offers "Mark as important" for a thread without the label', () => {
    const m = buildThreadMenu(thread, labels, 0, T, actions(), strings)
    const item = m.find((i) => 'id' in i && i.id === 'important')
    expect(item && item.kind === 'action' && item.label).toBe('Mark as important')
  })

  it('offers "Mark as not important" for an important thread', () => {
    const m = buildThreadMenu({ ...thread, labelIds: ['INBOX', 'IMPORTANT'] }, labels, 0, T, actions(), strings)
    const item = m.find((i) => 'id' in i && i.id === 'important')
    expect(item && item.kind === 'action' && item.label).toBe('Mark as not important')
  })

  it('sets the absolute state the thread is not currently in', () => {
    const a = actions()
    const m = buildThreadMenu(thread, labels, 0, T, a, strings)
    const item = m.find((i) => 'id' in i && i.id === 'important')
    if (item && item.kind === 'action') item.onSelect()
    expect(a.setImportant).toHaveBeenCalledWith(true)

    const b = actions()
    const m2 = buildThreadMenu({ ...thread, labelIds: ['IMPORTANT'] }, labels, 0, T, b, strings)
    const item2 = m2.find((i) => 'id' in i && i.id === 'important')
    if (item2 && item2.kind === 'action') item2.onSelect()
    expect(b.setImportant).toHaveBeenCalledWith(false)
  })
})
