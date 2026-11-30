// Tests: Contacts store — aggregates unique emails from messages with usage counts.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { upsertAccount } from '../src/main/store/accounts'
import { upsertMessages } from '../src/main/store/threads'
import { suggestContacts } from '../src/main/store/contacts'
import type { DB } from '../src/main/store/db'
import type { MessageRow } from '../src/shared/types'

function msg(id: string, over: Partial<MessageRow>): MessageRow {
  return {
    id,
    threadId: 't',
    from: '',
    to: '',
    cc: '',
    subject: 's',
    date: 1000,
    headerDate: null,
    messageIdHeader: '',
    referencesHeader: '',
    bodyHtml: null,
    bodyText: null,
    attachments: [],
    labelIds: [],
    ...over,
  }
}

test('aggregates unique emails across from/to/cc with count and lastUsedAt', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'me@corp.com', Buffer.from('rt')).id
  upsertMessages(db, a, [
    msg('m1', { from: 'Ann Smith <ann@corp.com>', to: 'me@corp.com', date: 1000 }),
    msg('m2', { from: 'me@corp.com', to: 'Ann Smith <ann@corp.com>, Bob <bob@corp.com>', date: 3000 }),
    msg('m3', { from: 'ann@corp.com', cc: 'Bob <bob@corp.com>', date: 2000 }),
  ])
  const rows = suggestContacts(db, a, 'a')
  const ann = rows.find((r) => r.email === 'ann@corp.com')!
  expect(ann).toBeDefined()
  expect(ann.name).toBe('Ann Smith')
  expect(ann.count).toBe(3) // m1 from, m2 to, m3 from
  expect(ann.lastUsedAt).toBe(3000)
})

test('always produces a null photoUrl — mail contains no photos', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'me@corp.com', Buffer.from('rt')).id
  upsertMessages(db, a, [msg('m1', { from: 'Ann Smith <ann@corp.com>', to: 'me@corp.com', date: 1000 })])
  const ann = suggestContacts(db, a, 'a').find((r) => r.email === 'ann@corp.com')!
  expect(ann.photoUrl).toBeNull()
})

test('excludes the account own address', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'me@corp.com', Buffer.from('rt')).id
  upsertMessages(db, a, [msg('m1', { from: 'me@corp.com', to: 'ann@corp.com', date: 1000 })])
  const emails = suggestContacts(db, a, '').map((r) => r.email)
  expect(emails).toContain('ann@corp.com')
  expect(emails).not.toContain('me@corp.com')
})

test('prefix match is case-insensitive on email OR any name word', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'me@corp.com', Buffer.from('rt')).id
  upsertMessages(db, a, [
    msg('m1', { from: 'Jane Wilson <jane@corp.com>', to: 'me@corp.com' }),
    msg('m2', { from: 'Karl Brown <karl@other.com>', to: 'me@corp.com' }),
  ])
  // matches by name word "Wilson"
  expect(suggestContacts(db, a, 'wil').map((r) => r.email)).toEqual(['jane@corp.com'])
  // matches by email prefix
  expect(suggestContacts(db, a, 'KAR').map((r) => r.email)).toEqual(['karl@other.com'])
  // no match
  expect(suggestContacts(db, a, 'zzz')).toEqual([])
})

test('most-frequent non-null name wins', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'me@corp.com', Buffer.from('rt')).id
  upsertMessages(db, a, [
    msg('m1', { from: 'Robert <rob@corp.com>', to: 'me@corp.com' }),
    msg('m2', { from: 'Bob <rob@corp.com>', to: 'me@corp.com' }),
    msg('m3', { from: 'Bob <rob@corp.com>', to: 'me@corp.com' }),
    msg('m4', { from: 'rob@corp.com', to: 'me@corp.com' }), // bare, ignored for name
  ])
  expect(suggestContacts(db, a, 'rob')[0].name).toBe('Bob')
})

test('same-domain boost ranks org contacts above equal-or-higher external counts', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'me@corp.com', Buffer.from('rt')).id
  upsertMessages(db, a, [
    // external contact appears more often
    msg('m1', { from: 'Ext One <ext@gmail.com>', to: 'me@corp.com', date: 5000 }),
    msg('m2', { from: 'Ext One <ext@gmail.com>', to: 'me@corp.com', date: 5000 }),
    msg('m3', { from: 'Ext One <ext@gmail.com>', to: 'me@corp.com', date: 5000 }),
    // org contact appears once
    msg('m4', { from: 'Org Guy <org@corp.com>', to: 'me@corp.com', date: 1000 }),
  ])
  const rows = suggestContacts(db, a, 'o')
  expect(rows[0].email).toBe('org@corp.com') // domain boost wins over count
})

test('domain boost is skipped for public-provider account domains', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'me@gmail.com', Buffer.from('rt')).id
  upsertMessages(db, a, [
    msg('m1', { from: 'Pop One <pop@gmail.com>', to: 'me@gmail.com', date: 1000 }),
    msg('m2', { from: 'Big Corp <corp@corp.com>', to: 'me@gmail.com', date: 5000 }),
    msg('m3', { from: 'Big Corp <corp@corp.com>', to: 'me@gmail.com', date: 5000 }),
  ])
  // no boost => pure count desc: corp (2) before pop (1)
  const rows = suggestContacts(db, a, '')
  expect(rows.map((r) => r.email)).toEqual(['corp@corp.com', 'pop@gmail.com'])
})

test('ties break by count desc then lastUsedAt desc', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'me@corp.com', Buffer.from('rt')).id
  upsertMessages(db, a, [
    msg('m1', { from: 'A <a@ext.com>', to: 'me@corp.com', date: 1000 }),
    msg('m2', { from: 'A <a@ext.com>', to: 'me@corp.com', date: 2000 }),
    msg('m3', { from: 'B <b@ext.com>', to: 'me@corp.com', date: 9000 }),
  ])
  // a: count 2, b: count 1 => a first
  expect(suggestContacts(db, a, '').map((r) => r.email)).toEqual(['a@ext.com', 'b@ext.com'])
})

test('respects the limit', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'me@corp.com', Buffer.from('rt')).id
  upsertMessages(
    db,
    a,
    Array.from({ length: 20 }, (_, i) => msg(`m${i}`, { from: `p${i} <p${i}@ext.com>`, to: 'me@corp.com' })),
  )
  expect(suggestContacts(db, a, 'p', 5)).toHaveLength(5)
  expect(suggestContacts(db, a, 'p')).toHaveLength(8) // default
})

test('scoped to the account', () => {
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'me@corp.com', Buffer.from('rt')).id
  const b = upsertAccount(db, 'other@corp.com', Buffer.from('rt')).id
  upsertMessages(db, a, [msg('m1', { from: 'Only A <onlya@corp.com>', to: 'me@corp.com' })])
  expect(suggestContacts(db, b, 'only')).toEqual([])
})
