/**
 * PKCE (Proof Key for Code Exchange) helpers for the OAuth flow: generates a
 * random code verifier, derives its SHA-256 code challenge, and builds the
 * Google authorization URL used to launch interactive sign-in — optionally
 * pre-selecting an account via `login_hint` so a reconnect skips the chooser.
 */

import { createHash, randomBytes } from 'node:crypto'

function base64url(buf: Buffer): string {
  return buf.toString('base64url')
}

export function generateVerifier(): string {
  return base64url(randomBytes(32))
}

export function challengeFromVerifier(verifier: string): string {
  return base64url(createHash('sha256').update(verifier).digest())
}

export function buildAuthUrl(opts: {
  clientId: string
  redirectUri: string
  challenge: string
  scope: string
  loginHint?: string
}): string {
  const params = new URLSearchParams({
    client_id: opts.clientId,
    redirect_uri: opts.redirectUri,
    response_type: 'code',
    scope: opts.scope,
    code_challenge: opts.challenge,
    code_challenge_method: 'S256',
    access_type: 'offline',
    prompt: 'consent',
  })
  // Pre-selects the account on Google's side so a reconnect lands on the right
  // one instead of the account chooser. Advisory only — the user can still pick
  // another account, which is why the reconnect handler verifies the result.
  if (opts.loginHint) params.set('login_hint', opts.loginHint)
  return `https://accounts.google.com/o/oauth2/v2/auth?${params.toString()}`
}
