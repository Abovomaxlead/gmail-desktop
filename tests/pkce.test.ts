// Tests: PKCE flow — verifier generation, challenge computation, and auth URL.

import { expect, test } from 'vitest'
import { buildAuthUrl, challengeFromVerifier, generateVerifier } from '../src/main/auth/pkce'

test('generateVerifier produces a 43+ char base64url string', () => {
  const v = generateVerifier()
  expect(v.length).toBeGreaterThanOrEqual(43)
  expect(v).toMatch(/^[A-Za-z0-9_-]+$/)
  expect(generateVerifier()).not.toBe(v)
})

test('challengeFromVerifier matches the RFC 7636 appendix B test vector', () => {
  expect(challengeFromVerifier('dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk')).toBe(
    'E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM',
  )
})

test('buildAuthUrl contains all required OAuth parameters', () => {
  const url = new URL(
    buildAuthUrl({
      clientId: 'cid-123',
      redirectUri: 'http://127.0.0.1:9999/callback',
      challenge: 'chal',
      scope: 'https://www.googleapis.com/auth/gmail.modify',
    }),
  )
  expect(url.origin + url.pathname).toBe('https://accounts.google.com/o/oauth2/v2/auth')
  expect(url.searchParams.get('client_id')).toBe('cid-123')
  expect(url.searchParams.get('redirect_uri')).toBe('http://127.0.0.1:9999/callback')
  expect(url.searchParams.get('response_type')).toBe('code')
  expect(url.searchParams.get('code_challenge')).toBe('chal')
  expect(url.searchParams.get('code_challenge_method')).toBe('S256')
  expect(url.searchParams.get('access_type')).toBe('offline')
  expect(url.searchParams.get('prompt')).toBe('consent')
  expect(url.searchParams.get('scope')).toBe('https://www.googleapis.com/auth/gmail.modify')
})

test('buildAuthUrl includes login_hint when a hint is given', () => {
  const url = new URL(
    buildAuthUrl({
      clientId: 'cid-123',
      redirectUri: 'http://127.0.0.1:9999/callback',
      challenge: 'chal',
      scope: 'https://www.googleapis.com/auth/gmail.modify',
      loginHint: 'a@example.com',
    }),
  )
  expect(url.searchParams.get('login_hint')).toBe('a@example.com')
  // prompt=consent must survive: it is what makes Google mint a new refresh token.
  expect(url.searchParams.get('prompt')).toBe('consent')
})

test('buildAuthUrl omits login_hint when no hint is given', () => {
  const url = new URL(
    buildAuthUrl({
      clientId: 'cid-123',
      redirectUri: 'http://127.0.0.1:9999/callback',
      challenge: 'chal',
      scope: 'https://www.googleapis.com/auth/gmail.modify',
    }),
  )
  expect(url.searchParams.has('login_hint')).toBe(false)
})
