/**
 * Per-account access-token provider: caches the current access token in
 * memory, refreshes it from the stored encrypted refresh token when expired
 * (coalescing concurrent refreshes into one in-flight request), and flags the
 * account as needing reconnect when Google reports the refresh token invalid.
 */

import type { DB } from '../store/db'
import { getRefreshTokenEnc, setConnectionState } from '../store/accounts'
import { InvalidGrantError, refreshAccessToken, type OAuthClientConfig } from './oauth'
import type { TokenCipher } from './token-cipher'

export class AuthNeededError extends Error {}

const EXPIRY_MARGIN_MS = 60_000

export class AccountTokenProvider {
  private cached: { token: string; expiresAt: number } | null = null
  private inFlight: Promise<string> | null = null

  constructor(
    private db: DB,
    private accountId: number,
    private cfg: OAuthClientConfig,
    private cipher: TokenCipher,
    private notify: () => void,
    private fetchFn: typeof fetch = fetch,
  ) {}

  seed(accessToken: string, expiresInSec: number): void {
    this.cached = { token: accessToken, expiresAt: Date.now() + expiresInSec * 1000 }
  }

  async getAccessToken(force = false): Promise<string> {
    if (!force && this.cached && Date.now() < this.cached.expiresAt - EXPIRY_MARGIN_MS) {
      return this.cached.token
    }
    if (!this.inFlight) {
      this.inFlight = this.refresh().finally(() => {
        this.inFlight = null
      })
    }
    return this.inFlight
  }

  private async refresh(): Promise<string> {
    const enc = getRefreshTokenEnc(this.db, this.accountId)
    if (!enc) throw new AuthNeededError(`account ${this.accountId} has no refresh token`)
    try {
      const t = await refreshAccessToken(this.cfg, this.cipher.decrypt(enc), this.fetchFn)
      this.seed(t.access_token, t.expires_in)
      return t.access_token
    } catch (e) {
      if (e instanceof InvalidGrantError) {
        setConnectionState(this.db, this.accountId, 'reconnect_needed')
        this.notify()
        throw new AuthNeededError(`account ${this.accountId} needs reconnect`)
      }
      throw e
    }
  }
}
