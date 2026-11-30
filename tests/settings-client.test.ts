// Tests: Gmail settings client — API requests and response handling.

import { expect, test } from 'vitest'
import { GmailSettingsClient } from '../src/main/gmail/settings-client'
import { SettingsService } from '../src/main/gmail/settings-service'
import { isScopeError, isUnavailable } from '../src/shared/scope'

interface Call {
  url: string
  method: string
  auth: string | undefined
  body: string | undefined
}

const tokens = (list: string[]) => {
  let i = 0
  return { getAccessToken: async (force = false) => (force ? list[++i] : list[i]) }
}
const noSleep = async (): Promise<void> => {}

// Extends the fake-Gmail-client harness (gmail-client.test.ts) to settings:
// a queue of {status, body} responses consumed in order, recording every call.
function fakeSettings(responses: { status: number; body?: unknown }[]): {
  client: GmailSettingsClient
  calls: Call[]
} {
  const calls: Call[] = []
  const fn = (async (url: any, init: any) => {
    calls.push({
      url: String(url),
      method: init?.method ?? 'GET',
      auth: init?.headers?.Authorization,
      body: init?.body,
    })
    const r = responses[Math.min(calls.length - 1, responses.length - 1)]
    return new Response(r.body === undefined ? undefined : JSON.stringify(r.body), { status: r.status })
  }) as typeof fetch
  return { client: new GmailSettingsClient(tokens(['at']), fn, noSleep), calls }
}

const INSUFFICIENT = {
  status: 403,
  body: { error: { code: 403, errors: [{ reason: 'insufficientPermissions' }] } },
}

test('client hits the settings sub-paths with the bearer token', async () => {
  const { client, calls } = fakeSettings([{ status: 200, body: { enableAutoReply: true } }])
  await client.getVacation()
  expect(calls[0].url).toBe('https://gmail.googleapis.com/gmail/v1/users/me/settings/vacation')
  expect(calls[0].auth).toBe('Bearer at')
})

test('vacation get/update round-trips through the app shape', async () => {
  const gmailVacation = {
    enableAutoReply: true,
    responseSubject: 'OOO',
    responseBodyPlainText: 'Back Monday',
    restrictToContacts: true,
    startTime: '1700000000000',
    endTime: '1700600000000',
  }
  const { client, calls } = fakeSettings([{ status: 200, body: gmailVacation }, { status: 200, body: gmailVacation }])
  const svc = new SettingsService(() => client)

  const got = await svc.getVacation(1)
  expect(got).toEqual({
    enabled: true,
    subject: 'OOO',
    bodyPlainText: 'Back Monday',
    restrictToContacts: true,
    startTime: 1700000000000,
    endTime: 1700600000000,
  })

  const set = await svc.setVacation(1, {
    enabled: true,
    subject: 'OOO',
    bodyPlainText: 'Back Monday',
    restrictToContacts: true,
    startTime: 1700000000000,
    endTime: 1700600000000,
  })
  expect(set).toEqual(got)
  expect(calls[1].method).toBe('PUT')
  // App number timestamps map back to Gmail string-epoch on the wire.
  expect(JSON.parse(calls[1].body!)).toEqual({
    enableAutoReply: true,
    responseSubject: 'OOO',
    responseBodyPlainText: 'Back Monday',
    restrictToContacts: true,
    startTime: '1700000000000',
    endTime: '1700600000000',
  })
  expect(svc.getScopeState(1)).toBe('ok')
})

test('filter create posts the curated spec and maps the result; delete calls DELETE', async () => {
  const created = {
    id: 'FILTER_1',
    criteria: { from: 'noise@x.com' },
    action: { addLabelIds: ['TRASH'], removeLabelIds: ['INBOX'] },
  }
  const { client, calls } = fakeSettings([{ status: 200, body: created }, { status: 200 }])
  const svc = new SettingsService(() => client)

  const row = await svc.createFilter(1, {
    criteria: { from: 'noise@x.com' },
    actions: { addLabelIds: ['TRASH'], removeLabelIds: ['INBOX'] },
  })
  expect(row).toEqual({
    id: 'FILTER_1',
    criteria: { from: 'noise@x.com' },
    actions: { addLabelIds: ['TRASH'], removeLabelIds: ['INBOX'] },
  })
  expect(calls[0].method).toBe('POST')
  expect(JSON.parse(calls[0].body!)).toEqual({
    criteria: { from: 'noise@x.com' },
    action: { addLabelIds: ['TRASH'], removeLabelIds: ['INBOX'] },
  })

  const del = await svc.deleteFilter(1, 'FILTER_1')
  expect(del).toEqual({ ok: true })
  expect(calls[1].method).toBe('DELETE')
  expect(calls[1].url).toContain('/settings/filters/FILTER_1')
})

test('listFilters tolerates Gmail omitting the filter key', async () => {
  const { client } = fakeSettings([{ status: 200, body: {} }])
  const svc = new SettingsService(() => client)
  expect(await svc.listFilters(1)).toEqual([])
})

test('imap/pop/language round-trip to booleans and strings', async () => {
  const { client, calls } = fakeSettings([
    { status: 200, body: { enabled: true } },
    { status: 200, body: { accessWindow: 'disabled' } },
    { status: 200, body: { displayLanguage: 'en' } },
  ])
  const svc = new SettingsService(() => client)
  expect(await svc.getImap(1)).toBe(true)
  expect(await svc.getPop(1)).toBe(false)
  expect(await svc.getLanguage(1)).toBe('en')
  expect(calls.map((c) => c.method)).toEqual(['GET', 'GET', 'GET'])
})

test('setPop enables with a fromNowOn window and disables with the disabled window', async () => {
  const { client, calls } = fakeSettings([
    { status: 200, body: { accessWindow: 'fromNowOn' } },
    { status: 200, body: { accessWindow: 'disabled' } },
  ])
  const svc = new SettingsService(() => client)

  // Enabling never exposes the whole mailbox ('allMail'), only mail from now on.
  expect(await svc.setPop(1, true)).toBe(true)
  expect(calls[0].method).toBe('PUT')
  expect(JSON.parse(calls[0].body!)).toEqual({ accessWindow: 'fromNowOn', disposition: 'leaveInInbox' })

  expect(await svc.setPop(1, false)).toBe(false)
  expect(JSON.parse(calls[1].body!)).toEqual({ accessWindow: 'disabled', disposition: 'leaveInInbox' })
})

test('a 403 insufficient-scope flips scope state and returns a typed scopeError', async () => {
  const { client } = fakeSettings([INSUFFICIENT])
  const svc = new SettingsService(() => client)
  expect(svc.getScopeState(7)).toBe('unknown')

  const r = await svc.getVacation(7)
  expect(isScopeError(r)).toBe(true)
  expect(r).toEqual({ scopeError: true })
  expect(svc.getScopeState(7)).toBe('insufficient')
})

test('a genuine non-scope error still throws', async () => {
  const { client } = fakeSettings([{ status: 500, body: { error: 'boom' } }])
  const svc = new SettingsService(() => client)
  await expect(svc.getVacation(1)).rejects.toMatchObject({ status: 500 })
})

test('signature reads and writes the primary sendAs alias', async () => {
  const sendAsList = {
    sendAs: [
      { sendAsEmail: 'alias@x.com', signature: 'A', isPrimary: false },
      { sendAsEmail: 'me@x.com', signature: 'old', isPrimary: true },
    ],
  }
  const { client, calls } = fakeSettings([
    { status: 200, body: sendAsList },
    { status: 200, body: sendAsList },
    { status: 200, body: { sendAsEmail: 'me@x.com', signature: 'new', isPrimary: true } },
  ])
  const svc = new SettingsService(() => client)

  expect(await svc.getSignature(1)).toBe('old')

  expect(await svc.setSignature(1, 'new')).toBe('new')
  expect(calls[2].method).toBe('PATCH')
  expect(calls[2].url).toContain('/settings/sendAs/me%40x.com')
  expect(JSON.parse(calls[2].body!)).toEqual({ signature: 'new' })
})

test('signature is unavailable (never patches a non-primary alias) when no primary exists', async () => {
  const sendAsList = { sendAs: [{ sendAsEmail: 'alias@x.com', signature: 'A', isPrimary: false }] }
  const { client, calls } = fakeSettings([
    { status: 200, body: sendAsList },
    { status: 200, body: sendAsList },
  ])
  const svc = new SettingsService(() => client)

  expect(isUnavailable(await svc.getSignature(1))).toBe(true)
  expect(isUnavailable(await svc.setSignature(1, 'new'))).toBe(true)
  // Only the two listSendAs reads happened — no PATCH against the non-primary alias.
  expect(calls.every((c) => c.method === 'GET')).toBe(true)
})
