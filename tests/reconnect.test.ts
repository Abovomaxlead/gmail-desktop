// Tests: Targeted account reconnect — email verification, no-write on mismatch, failure paths.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { listAccounts, setConnectionState, upsertAccount } from '../src/main/store/accounts'
import { performReconnect, sameEmail } from '../src/main/auth/reconnect'

function tokens(accessToken = 'at-1', refreshToken = 'rt-new') {
  return { accessToken, refreshToken }
}

test('sameEmail ignores case and surrounding whitespace', () => {
  expect(sameEmail('A@Example.com', 'a@example.com')).toBe(true)
  expect(sameEmail(' a@example.com ', 'a@example.com')).toBe(true)
  expect(sameEmail('a@example.com', 'b@example.com')).toBe(false)
})

test('a matching email persists the new refresh token and reports ok', async () => {
  const persisted: Array<[string, string]> = []
  const result = await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async () => tokens(),
    fetchEmail: async () => 'a@example.com',
    persist: (email, refreshToken) => persisted.push([email, refreshToken]),
  })
  expect(result).toEqual({ ok: true, email: 'a@example.com' })
  expect(persisted).toEqual([['a@example.com', 'rt-new']])
})

test('the login hint passed to the flow is the expected email', async () => {
  const hints: string[] = []
  await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async (hint) => {
      hints.push(hint)
      return tokens()
    },
    fetchEmail: async () => 'a@example.com',
    persist: () => {},
  })
  expect(hints).toEqual(['a@example.com'])
})

test('a case-different email still counts as a match', async () => {
  let persistCalls = 0
  const result = await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async () => tokens(),
    fetchEmail: async () => 'A@Example.COM',
    persist: () => persistCalls++,
  })
  expect(result.ok).toBe(true)
  expect(persistCalls).toBe(1)
})

test('a different email reports wrong_account and persists nothing', async () => {
  let persistCalls = 0
  const result = await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async () => tokens(),
    fetchEmail: async () => 'other@example.com',
    persist: () => persistCalls++,
  })
  expect(result).toEqual({
    ok: false,
    reason: 'wrong_account',
    expected: 'a@example.com',
    actual: 'other@example.com',
  })
  expect(persistCalls).toBe(0)
})

test('an aborted or failed auth flow reports failed and persists nothing', async () => {
  let persistCalls = 0
  const result = await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async () => {
      throw new Error('OAuth flow timed out after 5 minutes')
    },
    fetchEmail: async () => 'a@example.com',
    persist: () => persistCalls++,
  })
  expect(result.ok).toBe(false)
  // Narrows to the 'failed' member so .message is typed — 'wrong_account' has none.
  if (result.ok || result.reason !== 'failed') throw new Error('expected a failed result')
  expect(result.message).toContain('timed out')
  expect(persistCalls).toBe(0)
})

test('a failing profile lookup reports failed and persists nothing', async () => {
  let persistCalls = 0
  const result = await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async () => tokens(),
    fetchEmail: async () => {
      throw new Error('profile fetch failed: 500')
    },
    persist: () => persistCalls++,
  })
  expect(result.ok).toBe(false)
  if (result.ok) throw new Error('unreachable')
  expect(result.reason).toBe('failed')
  expect(persistCalls).toBe(0)
})

test('wrong_account leaves the store untouched: no new row, still reconnect_needed', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('rt-old'))
  setConnectionState(db, a.id, 'reconnect_needed')

  const result = await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async () => tokens(),
    fetchEmail: async () => 'other@example.com',
    persist: (email, refreshToken) => {
      upsertAccount(db, email, Buffer.from(refreshToken))
    },
  })

  expect(result.ok).toBe(false)
  const rows = listAccounts(db)
  expect(rows).toHaveLength(1)
  expect(rows[0].email).toBe('a@example.com')
  expect(rows[0].connectionState).toBe('reconnect_needed')
})

test('a match through the real store flips the account back to connected', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('rt-old'))
  setConnectionState(db, a.id, 'reconnect_needed')

  const result = await performReconnect({
    expectedEmail: 'a@example.com',
    runFlow: async () => tokens(),
    fetchEmail: async () => 'a@example.com',
    persist: (email, refreshToken) => {
      upsertAccount(db, email, Buffer.from(refreshToken))
    },
  })

  expect(result.ok).toBe(true)
  const rows = listAccounts(db)
  expect(rows).toHaveLength(1)
  expect(rows[0].id).toBe(a.id)
  expect(rows[0].connectionState).toBe('connected')
})
