// Tests: Image allowances store — per-account/per-sender external image permission tracking.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { allowImages, isImageAllowed } from '../src/main/store/images'

test('image allowance is per account and per sender, and idempotent', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@example.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'b@example.com', Buffer.from('rt')).id
  expect(isImageAllowed(db, a, 'news@shop.com')).toBe(false)
  allowImages(db, a, 'news@shop.com')
  allowImages(db, a, 'news@shop.com') // second call must not throw
  expect(isImageAllowed(db, a, 'news@shop.com')).toBe(true)
  expect(isImageAllowed(db, b, 'news@shop.com')).toBe(false)
})
