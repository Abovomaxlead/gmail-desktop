// Tests: Editable shortcut rows — rebind display and state tracking.

import { expect, test } from 'vitest'
import { t } from '../src/renderer/src/i18n'
import { editableShortcutRows } from '../src/renderer/src/lib/shortcuts'

test('editableShortcutRows yields one row per action in fixed group order', () => {
  const groups = editableShortcutRows('gmail', {}, 'linux', t)
  expect(groups.map((g) => g.group)).toEqual(['compose', 'navigation', 'actions', 'selection'])
  // no action appears twice within its group (e.g. openCheatSheet's ?/F1 collapse to one row)
  for (const g of groups) {
    const actions = g.rows.map((r) => r.action)
    expect(new Set(actions).size).toBe(actions.length)
  }
  // a non-overridden row shows its default (primary) key label, not overridden/disabled
  const actionsGroup = groups.find((g) => g.group === 'actions')!
  const archive = actionsGroup.rows.find((r) => r.action === 'archive')!
  expect(archive).toMatchObject({ disabled: false, overridden: false, keys: 'E' })
})

test('editableShortcutRows reflects a rebind and a disable', () => {
  const groups = editableShortcutRows('gmail', { archive: { keys: { key: 'y' } }, snooze: { keys: null } }, 'linux', t)
  const rows = groups.flatMap((g) => g.rows)
  const archive = rows.find((r) => r.action === 'archive')!
  expect(archive).toMatchObject({ overridden: true, disabled: false, keys: 'Y' })
  const snooze = rows.find((r) => r.action === 'snooze')!
  expect(snooze).toMatchObject({ overridden: true, disabled: true, keys: '' })
})
