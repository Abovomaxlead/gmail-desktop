// Tests: Label context menu — builds menu with color, visibility, edit, delete, sublabel, share options.

import { describe, it, expect, vi } from 'vitest'
import { buildLabelMenu, type LabelMenuActions, type LabelMenuStrings } from '../src/renderer/src/lib/labelMenu'
import type { LabelRow, AccountRow } from '../src/shared/types'
import { GMAIL_LABEL_COLORS } from '../src/shared/labelColors'
import { t } from '../src/renderer/src/i18n'

const label: LabelRow = {
  id: 'L1', name: 'Work', type: 'user', color: null, count: 3, unreadCount: 1,
  labelListVisibility: 'labelShow', messageListVisibility: 'show',
}
const accounts: AccountRow[] = [
  { id: 1, email: 'me@x.nl', connectionState: 'connected', notificationsMuted: false, color: null, badgeEnabled: true, notifySound: 'chime' },
  { id: 2, email: 'other@x.nl', connectionState: 'connected', notificationsMuted: false, color: null, badgeEnabled: true, notifySound: 'chime' },
]
const strings: LabelMenuStrings = {
  color: 'Color', clearColor: 'none',
  inLabelList: 'In label list', show: 'Show', showIfUnread: 'Show if unread', hide: 'Hide',
  inMessageList: 'In message list',
  edit: 'Edit', remove: 'Delete label', addSublabel: 'Add sublabel', share: 'Share to account',
}
function actions(): LabelMenuActions {
  return { setColor: vi.fn(), setListVisibility: vi.fn(), setMessageVisibility: vi.fn(), rename: vi.fn(), addSublabel: vi.fn(), remove: vi.fn(), share: vi.fn() }
}
const ids = (m: ReturnType<typeof buildLabelMenu>) => m.map((i) => ('id' in i ? i.id : i.kind))

describe('buildLabelMenu', () => {
  it('includes color, both visibility groups, edit, delete, sublabel and share', () => {
    const m = buildLabelMenu(label, accounts, 1, actions(), strings, t)
    expect(ids(m)).toContain('color')
    expect(ids(m)).toContain('list.labelShow')
    expect(ids(m)).toContain('list.labelShowIfUnread')
    expect(ids(m)).toContain('list.labelHide')
    expect(ids(m)).toContain('msg.show')
    expect(ids(m)).toContain('msg.hide')
    expect(ids(m)).toContain('edit')
    expect(ids(m)).toContain('delete')
    expect(ids(m)).toContain('sublabel')
    expect(ids(m)).toContain('share')
  })

  it('marks the current list-visibility radio as checked', () => {
    const m = buildLabelMenu(label, accounts, 1, actions(), strings, t)
    const show = m.find((i) => 'id' in i && i.id === 'list.labelShow')
    expect(show && show.kind === 'check' && show.checked).toBe(true)
    const hide = m.find((i) => 'id' in i && i.id === 'list.labelHide')
    expect(hide && hide.kind === 'check' && hide.checked).toBe(false)
  })

  it('selecting a list-visibility radio calls setListVisibility with that value', () => {
    const a = actions()
    const m = buildLabelMenu(label, accounts, 1, a, strings, t)
    const hide = m.find((i) => 'id' in i && i.id === 'list.labelHide')
    if (hide && hide.kind === 'check') hide.onSelect()
    expect(a.setListVisibility).toHaveBeenCalledWith('labelHide')
  })

  it('share submenu lists only OTHER accounts and calls share with the target id', () => {
    const a = actions()
    const m = buildLabelMenu(label, accounts, 1, a, strings, t)
    const share = m.find((i) => 'id' in i && i.id === 'share')
    expect(share && share.kind === 'submenu').toBe(true)
    if (share && share.kind === 'submenu') {
      expect(share.items).toHaveLength(1)
      const target = share.items[0]
      if (target.kind === 'action') target.onSelect()
    }
    expect(a.share).toHaveBeenCalledWith(2)
  })

  it('omits the share item when there is only one account', () => {
    const m = buildLabelMenu(label, [accounts[0]], 1, actions(), strings, t)
    expect(ids(m)).not.toContain('share')
  })

  it('add-sublabel calls addSublabel with the parent name prefix', () => {
    const a = actions()
    const m = buildLabelMenu(label, accounts, 1, a, strings, t)
    const sub = m.find((i) => 'id' in i && i.id === 'sublabel')
    if (sub && sub.kind === 'action') sub.onSelect()
    expect(a.addSublabel).toHaveBeenCalledWith('Work')
  })

  it('color items carry a swatch and a readable name instead of the raw hex', () => {
    const m = buildLabelMenu(label, accounts, 1, actions(), strings, t)
    const color = m.find((i) => 'id' in i && i.id === 'color')
    expect(color && color.kind === 'submenu').toBe(true)
    if (!color || color.kind !== 'submenu') return
    for (const c of GMAIL_LABEL_COLORS) {
      const item = color.items.find((i) => 'id' in i && i.id === `color.${c.bg}`)
      expect(item && item.kind === 'check').toBe(true)
      if (!item || item.kind !== 'check') continue
      expect(item.swatch).toBe(c.bg)
      expect(item.label).not.toBe(c.bg) // a name, not the hex string
      expect(item.label.length).toBeGreaterThan(0)
    }
  })

  it('the clear-color item has no swatch', () => {
    const m = buildLabelMenu(label, accounts, 1, actions(), strings, t)
    const color = m.find((i) => 'id' in i && i.id === 'color')
    if (!color || color.kind !== 'submenu') throw new Error('no color submenu')
    const none = color.items.find((i) => 'id' in i && i.id === 'color.none')
    expect(none && 'swatch' in none ? none.swatch : undefined).toBeUndefined()
  })
})
