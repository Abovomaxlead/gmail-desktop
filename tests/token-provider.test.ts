// Tests: Token provider — refresh caching and invalid grant handling.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { listAccounts, upsertAccount } from '../src/main/store/accounts'
import { AccountTokenProvider, AuthNeededError } from '../src/main/auth/token-provider'
import type { TokenCipher } from '../src/main/auth/token-cipher'

const plainCipher: TokenCipher = {
  encrypt: (p) => Buffer.from(p, 'utf8'),
  decrypt: (b) => b.toString('utf8'),
}
const cfg = { clientId: 'cid', clientSecret: 'sec' }

function tokenEndpoint(status: number, body: unknown): typeof fetch {
  return (async () =>
    new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })) as typeof fetch
}

test('getAccessToken refreshes once and caches until expiry', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', plainCipher.encrypt('rt-1'))
  let calls = 0
  const fetchFn = (async (...args: Parameters<typeof fetch>) => {
    calls++
    return tokenEndpoint(200, { access_token: `at-${calls}`, expires_in: 3600 })(...args)
  }) as typeof fetch
  const p = new AccountTokenProvider(db, a.id, cfg, plainCipher, () => {}, fetchFn)
  expect(await p.getAccessToken()).toBe('at-1')
  expect(await p.getAccessToken()).toBe('at-1') // cached
  expect(calls).toBe(1)
  expect(await p.getAccessToken(true)).toBe('at-2') // force
  expect(calls).toBe(2)
})

test('invalid_grant marks the account reconnect_needed, notifies, throws AuthNeededError', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', plainCipher.encrypt('rt-expired'))
  let notified = 0
  const p = new AccountTokenProvider(db, a.id, cfg, plainCipher, () => notified++, tokenEndpoint(400, { error: 'invalid_grant' }))
  await expect(p.getAccessToken()).rejects.toBeInstanceOf(AuthNeededError)
  expect(listAccounts(db)[0].connectionState).toBe('reconnect_needed')
  expect(notified).toBe(1)
})

test('seed() primes the cache so no refresh call happens', async () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', plainCipher.encrypt('rt-1'))
  const p = new AccountTokenProvider(db, a.id, cfg, plainCipher, () => {}, tokenEndpoint(500, {}))
  p.seed('seeded-at', 3600)
  expect(await p.getAccessToken()).toBe('seeded-at')
})

test('concurrent getAccessToken calls share one refresh request', async () => {
  let calls = 0
  const fetchFn = (async () => {
    calls++
    await new Promise((r) => setTimeout(r, 10))
    return new Response(JSON.stringify({ access_token: 'tok', expires_in: 3600 }), { status: 200 })
  }) as typeof fetch
  const db = openDb(':memory:')
  const account = upsertAccount(db, 'a@example.com', plainCipher.encrypt('refresh'))
  const p = new AccountTokenProvider(db, account.id, cfg, plainCipher, () => {}, fetchFn)
  const [t1, t2, t3] = await Promise.all([p.getAccessToken(), p.getAccessToken(), p.getAccessToken()])
  expect([t1, t2, t3]).toEqual(['tok', 'tok', 'tok'])
  expect(calls).toBe(1)
})
