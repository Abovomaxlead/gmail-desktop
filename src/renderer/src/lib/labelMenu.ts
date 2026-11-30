/**
 * Builds the right-click context menu for a label in the sidebar: color
 * picker submenu, label-list/message-list visibility toggles, edit/delete/
 * add-sublabel actions, and (when other accounts exist) a "share to account"
 * submenu. Pure data builder — consumed by the label's context-menu component
 * via the generic contextMenu.ts model.
 */

import type { MenuEntry, MenuItem } from './contextMenu'
import type { AccountRow, LabelRow } from '../../../shared/types'
import { GMAIL_LABEL_COLORS } from '../../../shared/labelColors'
import type { TFunction } from '../i18n'
import { labelColorName } from './labelColorNames'

export interface LabelMenuActions {
  setColor: (colorBg: string | null, colorText: string | null) => void
  setListVisibility: (v: 'labelShow' | 'labelShowIfUnread' | 'labelHide') => void
  setMessageVisibility: (v: 'show' | 'hide') => void
  rename: () => void
  addSublabel: (parentName: string) => void
  remove: () => void
  share: (targetAccountId: number) => void
}

export interface LabelMenuStrings {
  color: string
  clearColor: string
  inLabelList: string
  show: string
  showIfUnread: string
  hide: string
  inMessageList: string
  edit: string
  remove: string
  addSublabel: string
  share: string
}

export function buildLabelMenu(
  label: LabelRow,
  accounts: AccountRow[],
  currentAccountId: number,
  a: LabelMenuActions,
  s: LabelMenuStrings,
  t: TFunction,
): MenuEntry[] {
  const others = accounts.filter((acc) => acc.id !== currentAccountId)

  const colorItems: MenuItem[] = [
    { kind: 'action', id: 'color.none', label: s.clearColor, onSelect: () => a.setColor(null, null) },
    ...GMAIL_LABEL_COLORS.map((c) => ({
      kind: 'check' as const,
      id: `color.${c.bg}`,
      label: labelColorName(c.bg, t),
      swatch: c.bg,
      checked: label.color === c.bg,
      onSelect: () => a.setColor(c.bg, c.text),
    })),
  ]

  const entries: MenuEntry[] = [
    { kind: 'submenu', id: 'color', label: s.color, items: colorItems },
    { kind: 'separator' },
    { kind: 'header', id: 'h.list', label: s.inLabelList },
    { kind: 'check', id: 'list.labelShow', label: s.show, checked: label.labelListVisibility === 'labelShow', onSelect: () => a.setListVisibility('labelShow') },
    { kind: 'check', id: 'list.labelShowIfUnread', label: s.showIfUnread, checked: label.labelListVisibility === 'labelShowIfUnread', onSelect: () => a.setListVisibility('labelShowIfUnread') },
    { kind: 'check', id: 'list.labelHide', label: s.hide, checked: label.labelListVisibility === 'labelHide', onSelect: () => a.setListVisibility('labelHide') },
    { kind: 'header', id: 'h.msg', label: s.inMessageList },
    { kind: 'check', id: 'msg.show', label: s.show, checked: label.messageListVisibility === 'show', onSelect: () => a.setMessageVisibility('show') },
    { kind: 'check', id: 'msg.hide', label: s.hide, checked: label.messageListVisibility === 'hide', onSelect: () => a.setMessageVisibility('hide') },
    { kind: 'separator' },
    { kind: 'action', id: 'edit', label: s.edit, onSelect: () => a.rename() },
    { kind: 'action', id: 'delete', label: s.remove, danger: true, onSelect: () => a.remove() },
    { kind: 'action', id: 'sublabel', label: s.addSublabel, onSelect: () => a.addSublabel(label.name) },
  ]

  if (others.length > 0) {
    entries.push({ kind: 'separator' })
    entries.push({
      kind: 'submenu',
      id: 'share',
      label: s.share,
      items: others.map((acc) => ({ kind: 'action' as const, id: `share.${acc.id}`, label: acc.email, onSelect: () => a.share(acc.id) })),
    })
  }

  return entries
}
