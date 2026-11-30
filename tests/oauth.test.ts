// Tests: OAuth token flow — code exchange and token refresh.

import { expect, test } from 'vitest'
import { exchangeCode, GMAIL_SCOPE, GMAIL_SCOPES, InvalidGrantError, refreshAccessToken } from '../src/main/auth/oauth'

const cfg = { clientId: 'cid', clientSecret: 'sec' }

function fakeFetch(status: number, body: unknown): { calls: { url: string; body: URLSearchParams }[]; fn: typeof fetch } {
  const calls: { url: string; body: URLSearchParams }[] = []
  const fn = (async (url: any, init: any) => {
    calls.push({ url: String(url), body: new URLSearchParams(String(init.body)) })
    return new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })
  }) as typeof fetch
  return { calls, fn }
}

test('exchangeCode posts the code, verifier and client credentials', async () => {
  const { calls, fn } = fakeFetch(200, { access_token: 'at', refresh_token: 'rt', expires_in: 3599 })
  const tokens = await exchangeCode(cfg, 'the-code', 'the-verifier', 'http://127.0.0.1:1234/callback', fn)
  expect(tokens.access_token).toBe('at')
  expect(tokens.refresh_token).toBe('rt')
  expect(calls[0].url).toBe('https://oauth2.googleapis.com/token')
  expect(calls[0].body.get('grant_type')).toBe('authorization_code')
  expect(calls[0].body.get('code')).toBe('the-code')
  expect(calls[0].body.get('code_verifier')).toBe('the-verifier')
  expect(calls[0].body.get('redirect_uri')).toBe('http://127.0.0.1:1234/callback')
  expect(calls[0].body.get('client_id')).toBe('cid')
  expect(calls[0].body.get('client_secret')).toBe('sec')
})

test('refreshAccessToken posts the refresh token', async () => {
  const { calls, fn } = fakeFetch(200, { access_token: 'at2', expires_in: 3599 })
  const tokens = await refreshAccessToken(cfg, 'rt-1', fn)
  expect(tokens.access_token).toBe('at2')
  expect(calls[0].body.get('grant_type')).toBe('refresh_token')
  expect(calls[0].body.get('refresh_token')).toBe('rt-1')
})

test('refreshAccessToken throws InvalidGrantError on invalid_grant', async () => {
  const { fn } = fakeFetch(400, { error: 'invalid_grant' })
  await expect(refreshAccessToken(cfg, 'expired', fn)).rejects.toBeInstanceOf(InvalidGrantError)
})

test('other token errors throw a plain Error with the status', async () => {
  const { fn } = fakeFetch(500, { error: 'internal_failure' })
  await expect(refreshAccessToken(cfg, 'rt', fn)).rejects.toThrow(/500/)
})

test('a non-JSON error response throws a descriptive Error, not a SyntaxError', async () => {
  const fn = (async () => new Response('<html>Bad Gateway</html>', { status: 502 })) as typeof fetch
  const promise = refreshAccessToken(cfg, 'rt', fn)
  await expect(promise).rejects.toThrow(/502/)
  await expect(promise).rejects.not.toBeInstanceOf(SyntaxError)
})

test('GMAIL_SCOPES requests mail, settings, directory, drive and calendar access', () => {
  expect(GMAIL_SCOPES).toEqual([
    'https://www.googleapis.com/auth/gmail.modify',
    'https://www.googleapis.com/auth/gmail.settings.basic',
    'https://www.googleapis.com/auth/directory.readonly',
    'https://www.googleapis.com/auth/drive.metadata.readonly',
    'https://www.googleapis.com/auth/calendar.readonly',
  ])
  expect(GMAIL_SCOPE).toBe(GMAIL_SCOPES.join(' '))
})
