// Tests: Reconnect prompt state — which accounts are disconnected and when the modal should open.

import { expect, test } from 'vitest'
import { t } from '../src/renderer/src/i18n'
import {
  disconnectedAccounts,
  reconnectErrorMessage,
  shouldPromptReconnect,
  unpromptedDisconnected,
} from '../src/renderer/src/lib/reconnectState'

const connected = (id: number) => ({ id, email: `a${id}@example.com`, connectionState: 'connected' as const })
const broken = (id: number) => ({ id, email: `a${id}@example.com`, connectionState: 'reconnect_needed' as const })

test('disconnectedAccounts keeps only reconnect_needed accounts, in order', () => {
  expect(disconnectedAccounts([connected(1), broken(2), connected(3), broken(4)]).map((a) => a.id)).toEqual([2, 4])
})

test('disconnectedAccounts returns an empty list when everything is connected', () => {
  expect(disconnectedAccounts([connected(1), connected(2)])).toEqual([])
  expect(disconnectedAccounts([])).toEqual([])
})

test('shouldPromptReconnect is false when no account is disconnected', () => {
  expect(shouldPromptReconnect([connected(1), connected(2)], new Set())).toBe(false)
  expect(shouldPromptReconnect([], new Set())).toBe(false)
})

test('shouldPromptReconnect is true for a disconnected account not yet prompted', () => {
  expect(shouldPromptReconnect([connected(1), broken(2)], new Set())).toBe(true)
})

test('shouldPromptReconnect is false once every disconnected account was prompted', () => {
  // The user clicked "Later": ids 2 and 3 went into the prompted set.
  expect(shouldPromptReconnect([broken(2), broken(3)], new Set([2, 3]))).toBe(false)
})

test('shouldPromptReconnect is true again when a NEW account disconnects after Later', () => {
  expect(shouldPromptReconnect([broken(2), broken(3)], new Set([2]))).toBe(true)
})

test('a prompted account that reconnected does not keep the prompt open', () => {
  // id 2 was prompted and is now connected again; nothing else is broken.
  expect(shouldPromptReconnect([connected(2)], new Set([2]))).toBe(false)
})

test('unpromptedDisconnected lists exactly the accounts still needing a prompt', () => {
  expect(unpromptedDisconnected([connected(1), broken(2), broken(3)], new Set([2])).map((a) => a.id)).toEqual([3])
})

test('reconnectErrorMessage returns null for a successful reconnect', () => {
  expect(reconnectErrorMessage({ ok: true, email: 'a@example.com' }, t)).toBeNull()
})

test('reconnectErrorMessage names both addresses on a wrong-account reconnect', () => {
  expect(
    reconnectErrorMessage(
      { ok: false, reason: 'wrong_account', expected: 'a@example.com', actual: 'other@example.com' },
      t,
    ),
  ).toBe(
    'You signed in as other@example.com, but a@example.com is the account that needs reconnecting. Nothing was changed.',
  )
})

test('reconnectErrorMessage localizes the unknown-account case instead of leaking developer text', () => {
  expect(reconnectErrorMessage({ ok: false, reason: 'unknown_account' }, t)).toBe(
    'That account is no longer on this device. Nothing was changed.',
  )
})

test('reconnectErrorMessage interpolates machine output rather than translating it', () => {
  expect(reconnectErrorMessage({ ok: false, reason: 'failed', message: 'invalid_grant' }, t)).toBe(
    'Reconnecting failed: invalid_grant',
  )
})
