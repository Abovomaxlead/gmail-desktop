// Tests: Gmail API client retry logic — retries transient errors with exponential backoff.

import { expect, test } from 'vitest'
import { GmailClient } from '../src/main/gmail/client'

interface Call {
  url: string
  method: string
  auth: string | undefined
  body: string | undefined
}

function fakeGmail(responses: { status: number; body?: unknown }[]): { calls: Call[]; fn: typeof fetch } {
  const calls: Call[] = []
  const fn = (async (url: any, init: any) => {
    calls.push({
      url: String(url),
      method: init?.method ?? 'GET',
      auth: init?.headers?.Authorization,
      body: init?.body,
    })
    const r = responses[Math.min(calls.length - 1, responses.length - 1)]
    return new Response(JSON.stringify(r.body ?? {}), { status: r.status })
  }) as typeof fetch
  return { calls, fn }
}

const tokens = (list: string[]) => {
  let i = 0
  return { getAccessToken: async (force = false) => (force ? list[++i] : list[i]) }
}
const noSleep = async () => {}

function fakeClient(json: unknown, status = 200): { client: GmailClient; calls: Call[] } {
  const calls: Call[] = []
  const fn = (async (url: any, init: any) => {
    calls.push({
      url: String(url),
      method: init?.method ?? 'GET',
      auth: init?.headers?.Authorization,
      body: init?.body,
    })
    return new Response(json === null ? undefined : JSON.stringify(json), { status })
  }) as typeof fetch
  const client = new GmailClient(tokens(['at']), fn, noSleep)
  return { client, calls }
}

test('requests carry the bearer token and hit the right URL', async () => {
  const { calls, fn } = fakeGmail([{ status: 200, body: { emailAddress: 'a@example.com' } }])
  const c = new GmailClient(tokens(['at-1']), fn, noSleep)
  expect((await c.getProfile()).emailAddress).toBe('a@example.com')
  expect(calls[0].url).toBe('https://gmail.googleapis.com/gmail/v1/users/me/profile')
  expect(calls[0].auth).toBe('Bearer at-1')
})

test('listInboxThreads returns [] when Gmail omits the threads key', async () => {
  const { calls, fn } = fakeGmail([{ status: 200, body: { resultSizeEstimate: 0 } }])
  const c = new GmailClient(tokens(['at-1']), fn, noSleep)
  expect(await c.listInboxThreads(25)).toEqual([])
  expect(calls[0].url).toContain('/threads?labelIds=INBOX&maxResults=25')
})

test('a 401 forces one token refresh and a retry', async () => {
  const { calls, fn } = fakeGmail([{ status: 401 }, { status: 200, body: { id: 't1' } }])
  const c = new GmailClient(tokens(['stale', 'fresh']), fn, noSleep)
  await c.getThreadFull('t1')
  expect(calls).toHaveLength(2)
  expect(calls[0].auth).toBe('Bearer stale')
  expect(calls[1].auth).toBe('Bearer fresh')
})

test('429 retries with backoff then succeeds', async () => {
  const { calls, fn } = fakeGmail([{ status: 429 }, { status: 429 }, { status: 200, body: { id: 't1' } }])
  const c = new GmailClient(tokens(['at']), fn, noSleep)
  await c.getThreadFull('t1')
  expect(calls).toHaveLength(3)
})

test('a persistent 500 eventually throws with the status in the message', async () => {
  const { fn } = fakeGmail([{ status: 500 }])
  const c = new GmailClient(tokens(['at']), fn, noSleep)
  await expect(c.getThreadFull('t1')).rejects.toThrow(/500/)
})

test('modifyThread and sendMessage POST the right JSON bodies', async () => {
  const { calls, fn } = fakeGmail([{ status: 200 }, { status: 200, body: { id: 'm-new' } }])
  const c = new GmailClient(tokens(['at']), fn, noSleep)
  await c.modifyThread('t1', ['UNREAD'], ['INBOX'])
  await c.sendMessage('RAW64', 't1')
  expect(calls[0].url).toContain('/threads/t1/modify')
  expect(JSON.parse(calls[0].body!)).toEqual({ addLabelIds: ['UNREAD'], removeLabelIds: ['INBOX'] })
  expect(calls[1].url).toContain('/messages/send')
  expect(JSON.parse(calls[1].body!)).toEqual({ raw: 'RAW64', threadId: 't1' })
})

test('getThreadMetadata asks for the display headers', async () => {
  const { calls, fn } = fakeGmail([{ status: 200, body: { id: 't1' } }])
  const c = new GmailClient(tokens(['at']), fn, noSleep)
  await c.getThreadMetadata('t1')
  expect(calls[0].url).toContain('format=metadata')
  for (const h of ['Subject', 'From', 'To', 'Date']) expect(calls[0].url).toContain(`metadataHeaders=${h}`)
})

test('listHistory hits the history endpoint with startHistoryId and pageToken', async () => {
  const { client, calls } = fakeClient({ history: [], historyId: '99' })
  await client.listHistory('42', 'PT')
  expect(calls[0].url).toContain('/history?startHistoryId=42&pageToken=PT')
})

test('listThreadStubs builds labelIds, q, and pageToken params', async () => {
  const { client, calls } = fakeClient({ threads: [{ id: 't1' }], nextPageToken: 'N' })
  const r = await client.listThreadStubs({ labelIds: ['SPAM'], q: 'newer_than:90d', maxResults: 25, pageToken: 'P' })
  expect(calls[0].url).toContain('labelIds=SPAM')
  expect(calls[0].url).toContain(`q=${encodeURIComponent('newer_than:90d')}`)
  expect(r.threads).toHaveLength(1)
  expect(r.nextPageToken).toBe('N')
})

test('insertMessage posts raw with receivedTime source and labels', async () => {
  const { client, calls } = fakeClient({ id: 'new' })
  await client.insertMessage('RAW64', ['INBOX', 'UNREAD'])
  expect(calls[0].url).toContain('/messages?internalDateSource=receivedTime')
  expect(JSON.parse(calls[0].body!)).toEqual({ raw: 'RAW64', labelIds: ['INBOX', 'UNREAD'] })
})

test('errors carry the http status', async () => {
  const { client } = fakeClient(null, 404)
  await expect(client.listHistory('42')).rejects.toMatchObject({ status: 404 })
})

test('watch posts topicName and INBOX label filter', async () => {
  const { client, calls } = fakeClient({ historyId: '99', expiration: '1700000000000' })
  const r = await client.watch('projects/p/topics/t')
  expect(r).toEqual({ historyId: '99', expiration: '1700000000000' })
  expect(calls[0].url).toBe('https://gmail.googleapis.com/gmail/v1/users/me/watch')
  expect(calls[0].method).toBe('POST')
  expect(JSON.parse(calls[0].body!)).toEqual({
    topicName: 'projects/p/topics/t',
    labelIds: ['INBOX'],
  })
})

test('stopWatch posts to the stop endpoint', async () => {
  const { client, calls } = fakeClient({})
  await client.stopWatch()
  expect(calls[0].url).toBe('https://gmail.googleapis.com/gmail/v1/users/me/stop')
  expect(calls[0].method).toBe('POST')
})
