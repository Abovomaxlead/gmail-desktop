// Tests: Account drag drop targets — filters accounts for inter-account thread transfers.

import { expect, test } from 'vitest'
import { dropTargets } from '../src/renderer/src/lib/dropTargets'
import type { AccountRow } from '../src/shared/types'

function acct(id: number, email: string): AccountRow {
  return { id, email, connectionState: 'connected', notificationsMuted: false, color: null, badgeEnabled: true, notifySound: 'chime' }
}

const a = acct(1, 'a@x.com')
const b = acct(2, 'b@x.com')
const c = acct(3, 'c@x.com')

test('excludes the active account', () => {
  expect(dropTargets([a, b, c], 1)).toEqual([b, c])
})

test('preserves the given order of the remaining accounts', () => {
  expect(dropTargets([a, b, c], 2)).toEqual([a, c])
})

test('returns empty when only the active account exists', () => {
  expect(dropTargets([a], 1)).toEqual([])
})

test('returns all accounts when the active id matches none', () => {
  expect(dropTargets([a, b], 99)).toEqual([a, b])
})

test('returns empty for an empty account list', () => {
  expect(dropTargets([], 1)).toEqual([])
})
