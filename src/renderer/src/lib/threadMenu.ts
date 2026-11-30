/**
 * Builds the right-click/hover context menu for a thread row: reply/reply-all/
 * forward, archive/trash, read-toggle, importance toggle, snooze presets
 * submenu, move-to submenu, label-as submenu, mute, and search-from-sender.
 * Pure data builder
 * consumed via the generic contextMenu.ts model; composes moveTo.ts and
 * snoozePresets.ts for their respective submenus.
 */

import type { MenuEntry, MenuItem } from './contextMenu'
import type { LabelRow, ThreadRow } from '../../../shared/types'
import { moveToTargets, type MoveTarget } from './moveTo'
import { snoozePresets } from './snoozePresets'
import { emailOf, splitAddresses } from '../../../shared/address'
import type { TFunction } from '../i18n'

export interface ThreadMenuActions {
  reply: () => void
  replyAll: () => void
  forward: () => void
  archive: () => void
  trash: () => void
  toggleRead: () => void
  setImportant: (important: boolean) => void
  snooze: (at: number) => void
  move: (target: MoveTarget) => void
  setLabels: (add: string[], remove: string[]) => void
  mute: () => void
  searchFromSender: (email: string) => void
}

export interface ThreadMenuStrings {
  reply: string
  replyAll: string
  forward: string
  archive: string
  trash: string
  markRead: string
  markUnread: string
  markImportant: string
  markNotImportant: string
  snooze: string
  moveTo: string
  labelAs: string
  mute: string
  searchFrom: string // contains "{sender}"
  noLabels: string
}

export function buildThreadMenu(
  thread: ThreadRow,
  labels: LabelRow[],
  now: number,
  t: TFunction,
  a: ThreadMenuActions,
  s: ThreadMenuStrings,
): MenuEntry[] {
  const email = emailOf(splitAddresses(thread.participants)[0] ?? thread.participants)
  const users = labels.filter((l) => l.type === 'user')

  const labelItems: MenuItem[] =
    users.length === 0
      ? [{ kind: 'action', id: 'nolabels', label: s.noLabels, disabled: true, onSelect: () => {} }]
      : users.map((l) => {
          const applied = thread.labelIds.includes(l.id)
          return {
            kind: 'check' as const,
            id: `label.${l.id}`,
            label: l.name,
            checked: applied,
            onSelect: () => a.setLabels(applied ? [] : [l.id], applied ? [l.id] : []),
          }
        })

  const snoozeItems: MenuItem[] = snoozePresets(now, t).map((p) => ({
    kind: 'action' as const,
    id: `snooze.${p.id}`,
    label: p.label,
    onSelect: () => a.snooze(p.at),
  }))

  const moveItems: MenuItem[] = moveToTargets(thread, labels, t).map((tgt) => ({
    kind: 'action' as const,
    id: `move.${tgt.id}`,
    label: tgt.name,
    onSelect: () => a.move(tgt),
  }))

  return [
    { kind: 'action', id: 'reply', label: s.reply, onSelect: a.reply },
    { kind: 'action', id: 'replyAll', label: s.replyAll, onSelect: a.replyAll },
    { kind: 'action', id: 'forward', label: s.forward, onSelect: a.forward },
    { kind: 'separator' },
    { kind: 'action', id: 'archive', label: s.archive, onSelect: a.archive },
    { kind: 'action', id: 'trash', label: s.trash, danger: true, onSelect: a.trash },
    { kind: 'action', id: 'read', label: thread.unread ? s.markRead : s.markUnread, onSelect: a.toggleRead },
    {
      kind: 'action',
      id: 'important',
      // Gmail's importance markers are the IMPORTANT label; the menu offers the
      // absolute state the thread is not currently in.
      label: thread.labelIds.includes('IMPORTANT') ? s.markNotImportant : s.markImportant,
      onSelect: () => a.setImportant(!thread.labelIds.includes('IMPORTANT')),
    },
    { kind: 'submenu', id: 'snooze', label: s.snooze, items: snoozeItems },
    { kind: 'separator' },
    { kind: 'submenu', id: 'move', label: s.moveTo, items: moveItems },
    { kind: 'submenu', id: 'label', label: s.labelAs, items: labelItems },
    { kind: 'action', id: 'mute', label: s.mute, onSelect: a.mute },
    { kind: 'separator' },
    { kind: 'action', id: 'search', label: s.searchFrom.replace('{sender}', email), onSelect: () => a.searchFromSender(email) },
  ]
}
