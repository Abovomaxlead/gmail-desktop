// Tests: AccountSwitcher drag detection — opens menu for dragged labels and threads.

import { expect, test } from 'vitest'
import { shouldOpenMenuForDragTypes, THREAD_TRANSFER_TYPE } from '../src/renderer/src/components/AccountSwitcher'
import { LABEL_TRANSFER_TYPE } from '../src/renderer/src/lib/labelDrag'

test('opens the menu for a dragged label too', () => {
  expect(shouldOpenMenuForDragTypes([LABEL_TRANSFER_TYPE])).toBe(true)
})

test('opens the menu when the drag payload carries the thread-transfer type', () => {
  expect(shouldOpenMenuForDragTypes([THREAD_TRANSFER_TYPE])).toBe(true)
})

test('opens the menu when the thread-transfer type is mixed with other types', () => {
  expect(shouldOpenMenuForDragTypes(['text/plain', THREAD_TRANSFER_TYPE])).toBe(true)
})

test('does not open the menu for unrelated drags (e.g. files)', () => {
  expect(shouldOpenMenuForDragTypes(['Files'])).toBe(false)
})

test('does not open the menu for an empty type list', () => {
  expect(shouldOpenMenuForDragTypes([])).toBe(false)
})
