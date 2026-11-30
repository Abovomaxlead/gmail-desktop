/**
 * Google OAuth 2.0 (PKCE) flow for Gmail account sign-in/reconnect: defines the
 * requested scopes, exchanges an authorization code or refresh token for
 * access tokens via Google's token endpoint, and runs the interactive
 * consent flow through a local loopback HTTP server plus the system browser.
 */

import http from 'node:http'
import type { AddressInfo } from 'node:net'
import { shell } from 'electron'
import { buildAuthUrl, challengeFromVerifier, generateVerifier } from './pkce'

// Space-delimited OAuth scope list. gmail.modify drives all mail features;
// gmail.settings.basic unlocks the Gmail settings tabs (vacation, filters,
// signature, imap/pop, language); directory.readonly powers Workspace
// directory autocomplete while composing; drive.metadata.readonly powers the
// compose "insert from Drive" picker, which only ever calls files.list for
// id/name/mimeType/modifiedTime/webViewLink/iconLink — deliberately NOT
// drive.readonly, which is on Google's restricted list and would let a stolen
// token exfiltrate the user's entire Drive. A future Drive feature that needs
// file content will have to widen this and ask everyone to reconnect;
// calendar.readonly powers the compose "propose times" free/busy lookup
// (read-only — nothing here creates or edits events). Existing account
// tokens predate the later scopes —
// settings calls 403 until the user reconnects (per-account banner),
// directory search silently degrades to no directory results, and Drive and
// Calendar IPC handlers return a typed ScopeError, until then.
export const GMAIL_SCOPES = [
  'https://www.googleapis.com/auth/gmail.modify',
  'https://www.googleapis.com/auth/gmail.settings.basic',
  'https://www.googleapis.com/auth/directory.readonly',
  'https://www.googleapis.com/auth/drive.metadata.readonly',
  'https://www.googleapis.com/auth/calendar.readonly',
]
export const GMAIL_SCOPE = GMAIL_SCOPES.join(' ')
const TOKEN_URL = 'https://oauth2.googleapis.com/token'
const FLOW_TIMEOUT_MS = 5 * 60_000

export interface OAuthClientConfig {
  clientId: string
  clientSecret: string
}

export interface TokenResponse {
  access_token: string
  refresh_token?: string
  expires_in: number
}

export class InvalidGrantError extends Error {}

export async function exchangeCode(
  cfg: OAuthClientConfig,
  code: string,
  verifier: string,
  redirectUri: string,
  fetchFn: typeof fetch = fetch,
): Promise<TokenResponse> {
  return tokenRequest(
    {
      grant_type: 'authorization_code',
      code,
      code_verifier: verifier,
      redirect_uri: redirectUri,
      client_id: cfg.clientId,
      client_secret: cfg.clientSecret,
    },
    fetchFn,
  )
}

export async function refreshAccessToken(
  cfg: OAuthClientConfig,
  refreshToken: string,
  fetchFn: typeof fetch = fetch,
): Promise<TokenResponse> {
  return tokenRequest(
    {
      grant_type: 'refresh_token',
      refresh_token: refreshToken,
      client_id: cfg.clientId,
      client_secret: cfg.clientSecret,
    },
    fetchFn,
  )
}

async function tokenRequest(params: Record<string, string>, fetchFn: typeof fetch): Promise<TokenResponse> {
  const res = await fetchFn(TOKEN_URL, {
    method: 'POST',
    headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
    body: new URLSearchParams(params).toString(),
  })
  const raw = await res.text()
  let body: TokenResponse & { error?: string }
  try {
    body = JSON.parse(raw) as TokenResponse & { error?: string }
  } catch {
    if (!res.ok) {
      throw new Error(`token endpoint returned ${res.status}: ${raw.slice(0, 200)}`)
    }
    throw new Error(`token endpoint returned an unparseable response: ${raw.slice(0, 200)}`)
  }
  if (!res.ok) {
    if (body.error === 'invalid_grant') throw new InvalidGrantError('refresh token expired or revoked')
    throw new Error(`token endpoint returned ${res.status}: ${body.error ?? 'unknown error'}`)
  }
  return body
}

export async function runAuthFlow(
  cfg: OAuthClientConfig,
  loginHint?: string,
): Promise<{ refreshToken: string; accessToken: string; expiresIn: number }> {
  const verifier = generateVerifier()
  const { code, redirectUri } = await captureAuthCode(cfg.clientId, challengeFromVerifier(verifier), loginHint)
  const tokens = await exchangeCode(cfg, code, verifier, redirectUri)
  if (!tokens.refresh_token) {
    throw new Error(
      'Google did not return a refresh token — remove the app at myaccount.google.com/permissions and retry',
    )
  }
  return { refreshToken: tokens.refresh_token, accessToken: tokens.access_token, expiresIn: tokens.expires_in }
}

function captureAuthCode(
  clientId: string,
  challenge: string,
  loginHint?: string,
): Promise<{ code: string; redirectUri: string }> {
  return new Promise((resolve, reject) => {
    let redirectUri = ''
    let timer: NodeJS.Timeout | undefined
    const server = http.createServer((req, res) => {
      const url = new URL(req.url ?? '/', 'http://127.0.0.1')
      if (url.pathname !== '/callback') {
        res.writeHead(404)
        res.end()
        return
      }
      const code = url.searchParams.get('code')
      const err = url.searchParams.get('error')
      res.writeHead(200, { 'Content-Type': 'text/html' })
      res.end('<h1>Signed in — you can close this tab and return to Gmail.</h1>')
      clearTimeout(timer)
      server.close()
      if (code) resolve({ code, redirectUri })
      else reject(new Error(`OAuth consent failed: ${err ?? 'no code returned'}`))
    })
    server.on('error', (err) => {
      clearTimeout(timer)
      reject(new Error(`OAuth loopback server error: ${String(err)}`))
    })
    timer = setTimeout(() => {
      server.close()
      reject(new Error('OAuth flow timed out after 5 minutes'))
    }, FLOW_TIMEOUT_MS)
    server.listen(0, '127.0.0.1', () => {
      const port = (server.address() as AddressInfo).port
      redirectUri = `http://127.0.0.1:${port}/callback`
      shell
        .openExternal(buildAuthUrl({ clientId, redirectUri, challenge, scope: GMAIL_SCOPE, loginHint }))
        .catch((err) => {
          clearTimeout(timer)
          server.close()
          reject(new Error(`Could not open the system browser: ${String(err)}`))
        })
    })
  })
}
