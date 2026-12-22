// The Electron half of the OAuth flow; the pure parts live in google-oauth.ts and 'electron'
// is required lazily so this module stays importable under Vitest.
//
// Consent loads in a view on the Gmail views' session partition, so the user only grants
// permission rather than signing in again, and the loopback redirect is intercepted before
// it loads. Every refresh re-checks the account is still linked before saving.
//
// A failed refresh is not an expired link. Only Google answering `invalid_grant` means the
// refresh token is dead and a new consent is needed; no network after a laptop wakes, a
// timeout or a 5xx just means "not now", and the next call tries again. grantRejected() is
// what the reconnect banner reads, so a morning without Wi-Fi does not ask for a reconnect.

import type { BrowserWindow } from 'electron';
import {
  authUrl,
  codeExchangeBody,
  refreshBody,
  applyTokenResponse,
  parseCallback,
  isConsentRefusal,
  pkce,
  isExpired,
  TOKEN_ENDPOINT,
  type OAuthConfig,
  type StoredToken,
} from './google-oauth';
import { memoise } from '../core/concurrency';
import { notifyLog } from '../notify/notify-log';
import type { OAuthStore } from './oauth-store';
import { isLinkableDomain, LINKABLE_DOMAINS } from './account-targets';


//===========================
// Types
//===========================


/** A token endpoint that answered with an error, carrying Google's own error code */
class TokenEndpointError extends Error {
  constructor(
    message: string,
    readonly status: number,
    readonly code: string | undefined,
  ) {
    super(message);
  }
}


//===========================
// Constants
//===========================

// enough for a human to sign in, bounded so a dead consent page cannot hang the flow forever
const CONSENT_TIMEOUT_MS = 2 * 60 * 1000;


//===========================
// Module state
//===========================

const inFlightRefresh = new Map<string, Promise<string | null>>();

// Accounts whose refresh token Google refused. Cleared by any later successful refresh and by a
// new consent.
const rejectedGrants = new Set<string>();


//===========================
// Exported functions
//===========================

/**
 * Runs the consent flow and stores the resulting token
 *
 * @param win the window the consent view is parented to
 * @param partition the session the Gmail views already use
 * @param cfg
 * @param store
 * @param email the account being linked, used as the login hint
 * @param now epoch ms
 * @returns ok, or the reason the link failed
 */
export async function connectAccount(
  win: BrowserWindow,
  partition: string,
  cfg: OAuthConfig,
  store: OAuthStore,
  email: string,
  now = Date.now(),
): Promise<{ ok: true } | { ok: false; error: string }> {
  // An account that already holds a token may renew it whatever its domain
  if (!isLinkableDomain(email) && !store.get(email)) {
    const domains = LINKABLE_DOMAINS.map((d) => `@${d}`).join(', ');
    return { ok: false, error: `Alleen accounts van ${domains} kunnen gekoppeld worden` };
  }

  const { verifier, challenge } = pkce();
  const consent = await consentCode(win, partition, cfg, challenge, email);
  if ('error' in consent) return { ok: false, error: consent.error };

  let json: Record<string, unknown>;
  try {
    json = await postForm(TOKEN_ENDPOINT, codeExchangeBody(cfg, consent.code, verifier));
  } catch (e) {
    return { ok: false, error: `Inwisselen mislukt: ${(e as Error).message}` };
  }
  const token = applyTokenResponse(store.get(email) ?? null, json, now);
  if ('error' in token) return { ok: false, error: token.error };
  store.set(email, token);
  rejectedGrants.delete(email);
  return { ok: true };
}

/**
 * Refreshes an account's token whether or not it had expired
 *
 * @param cfg
 * @param store
 * @param email
 * @param now epoch ms
 * @returns a fresh access token, or null when the account can no longer be refreshed
 */
export async function forceRefresh(
  cfg: OAuthConfig,
  store: OAuthStore,
  email: string,
  now = Date.now(),
): Promise<string | null> {
  return refreshAndStore(cfg, store, email, now);
}

/**
 * The access token to call the API with, refreshing it only once it has expired
 *
 * @param cfg
 * @param store
 * @param email
 * @param now epoch ms
 * @returns an access token, or null when the account is not usable
 */
export async function accessTokenFor(
  cfg: OAuthConfig,
  store: OAuthStore,
  email: string,
  now = Date.now(),
): Promise<string | null> {
  const token = store.get(email);
  if (!token) return null;
  if (!isExpired(token, now)) return token.accessToken;
  return refreshAndStore(cfg, store, email, now);
}

/**
 * Whether Google refused this account's refresh token on the last try
 *
 * The one failure a reconnect fixes. Anything else that made a refresh fail is left for the
 * next call to retry.
 *
 * @param email
 * @returns true once the grant is known to be dead, until a refresh or consent succeeds
 */
export function grantRejected(email: string): boolean {
  return rejectedGrants.has(email);
}

/**
 * Posts a urlencoded body and reads the JSON back. Exported so other flows in this
 * folder (e.g. revoking a grant) reuse it instead of a second HTTP helper.
 *
 * @param url
 * @param body
 * @returns the parsed response
 */
export async function postForm(url: string, body: string): Promise<Record<string, unknown>> {
  const { net } = require('electron') as typeof import('electron');
  return await new Promise((resolve, reject) => {
    const req = net.request({ url, method: 'POST' });
    req.setHeader('Content-Type', 'application/x-www-form-urlencoded');
    req.on('response', (res) => {
      const chunks: Buffer[] = [];
      res.on('data', (c: Buffer) => chunks.push(c));
      res.on('end', () => {
        const text = Buffer.concat(chunks).toString('utf8');
        // A 2xx with no body (e.g. Google's revoke endpoint) is a success, not unparsable
        if (res.statusCode >= 200 && res.statusCode < 300 && !text.trim()) {
          resolve({});
          return;
        }
        let json: Record<string, unknown>;
        try {
          json = JSON.parse(text) as Record<string, unknown>;
        } catch {
          reject(new TokenEndpointError(`onleesbaar antwoord (HTTP ${res.statusCode})`, res.statusCode, undefined));
          return;
        }
        if (res.statusCode >= 400) {
          const code = typeof json.error === 'string' ? json.error : undefined;
          reject(
            new TokenEndpointError(
              String(json.error_description ?? json.error ?? `HTTP ${res.statusCode}`),
              res.statusCode,
              code,
            ),
          );
          return;
        }
        resolve(json);
      });
      res.on('error', reject);
    });
    req.on('error', reject);
    req.write(body);
    req.end();
  });
}

export type { StoredToken };


//===========================
// Helper functions
//===========================

/**
 * Saves a refreshed token only if the account is still linked
 *
 * @param store
 * @param email
 * @param next
 * @returns false when the account was removed during the round trip
 * @private
 */
function storeIfStillLinked(store: OAuthStore, email: string, next: StoredToken): boolean {
  if (!store.get(email)) return false;
  store.set(email, next);
  return true;
}

/**
 * Refreshes the stored token and saves it, coalescing concurrent callers for the same account
 *
 * memoise keeps one in-flight request per email; the entry is cleared as soon as it settles,
 * successfully or not, so a later expiry starts a fresh refresh instead of replaying this one.
 *
 * @param cfg
 * @param store
 * @param email
 * @param now epoch ms
 * @returns a fresh access token, or null when the account can no longer be refreshed
 * @private
 */
function refreshAndStore(
  cfg: OAuthConfig,
  store: OAuthStore,
  email: string,
  now: number,
): Promise<string | null> {
  const token = store.get(email);
  if (!token) return Promise.resolve(null);
  return memoise(inFlightRefresh, email, async () => {
    try {
      const json = await postForm(TOKEN_ENDPOINT, refreshBody(cfg, token.refreshToken));
      const next = applyTokenResponse(token, json, now);
      if ('error' in next) {
        notifyLog(`[oauth] refresh ${email}: ${next.error} (will retry)`);
        return null;
      }
      if (!storeIfStillLinked(store, email, next)) return null;
      rejectedGrants.delete(email);
      return next.accessToken;
    } catch (e) {
      const rejected = e instanceof TokenEndpointError && e.code === 'invalid_grant';
      if (rejected) rejectedGrants.add(email);
      const status = e instanceof TokenEndpointError ? `HTTP ${e.status}` : 'no answer';
      notifyLog(
        `[oauth] refresh ${email} failed (${status}): ${(e as Error).message}` +
          (rejected ? ' — grant rejected, reconnect needed' : ' (will retry)'),
      );
      return null;
    }
  }).finally(() => inFlightRefresh.delete(email));
}

/**
 * Shows the consent page and catches the code off the intercepted redirect
 *
 * @param win
 * @param partition
 * @param cfg
 * @param challenge the PKCE challenge
 * @param loginHint
 * @returns the code, or why consent did not produce one
 * @private
 */
async function consentCode(
  win: BrowserWindow,
  partition: string,
  cfg: OAuthConfig,
  challenge: string,
  loginHint: string,
): Promise<{ code: string } | { error: string }> {
  const { WebContentsView } = require('electron') as typeof import('electron');
  const view = new WebContentsView({ webPreferences: { partition, contextIsolation: true } });
  // Held: a destroyed view no longer has a webContents to reach through
  const contents = view.webContents;
  const [width, height] = win.getContentSize();
  view.setBounds({ x: 0, y: 0, width, height });
  win.contentView.addChildView(view);

  let settleWith: (r: { code: string } | { error: string }) => void = () => {};
  let settled = false;
  const done = new Promise<{ code: string } | { error: string }>((resolve) => {
    settleWith = (r) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      resolve(r);
    };
    const onNavigate = (e: { preventDefault(): void }, url: string) => {
      const result = parseCallback(url);
      if (!result) return;
      e.preventDefault();
      settleWith(result.code ? { code: result.code } : { error: result.error ?? 'onbekende fout' });
    };
    contents.on('will-navigate', onNavigate);
    contents.on('will-redirect', onNavigate);
    contents.on('destroyed', () => settleWith({ error: 'toestemmingsvenster gesloten' }));
    const onPage = (url: string) => {
      if (isConsentRefusal(url)) settleWith({ error: 'Google weigerde de toestemming' });
    };
    contents.on('did-navigate', (_e, url) => onPage(url));
    // Google may move to its error page without loading a new one
    contents.on('did-navigate-in-page', (_e, url, isMainFrame) => {
      if (isMainFrame) onPage(url);
    });
    // The view covers the whole window, so Escape is the way out without waiting for the
    // timeout on a page that never redirects and is not recognised above.
    contents.on('before-input-event', (e, input) => {
      if (input.type !== 'keyDown' || input.key !== 'Escape') return;
      e.preventDefault();
      settleWith({ error: 'geannuleerd' });
    });
    contents.on('did-fail-load', (_e, _code, _description, _url, isMainFrame) => {
      // A sub-frame (ad, tracker, favicon) failing is routine noise; only the page itself matters.
      if (isMainFrame) settleWith({ error: 'laden van de toestemmingspagina mislukt' });
    });
    const timer = setTimeout(
      () => settleWith({ error: 'toestemmingsvenster verlopen' }),
      CONSENT_TIMEOUT_MS,
    );
  });

  // Not awaited: a load that hangs must not hold back a cancel
  contents
    .loadURL(authUrl({ clientId: cfg.clientId, challenge, loginHint }))
    .catch((e: Error) => settleWith({ error: `laden mislukt: ${e.message}` }));
  contents.focus();

  const result = await done;
  try {
    win.contentView.removeChildView(view);
  } catch {
  }
  if (!contents.isDestroyed()) contents.close();
  return result;
}
