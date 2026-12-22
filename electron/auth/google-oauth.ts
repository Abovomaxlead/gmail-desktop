// OAuth for the Gmail API, separate from the Gmail views' cookie sign-in; the two share
// only the session partition the consent page is shown in.
//
// Authorization code + PKCE on a loopback redirect nothing listens on, because the
// navigation to it is intercepted. `access_type=offline` with `prompt=consent` is required
// or a second run returns no refresh token, and a refresh response never carries a new one.
//
// Changing SCOPES invalidates every stored token via hasScopes. userinfo.email is for the
// push relay, which maps a connection to an account and closes with 4401 without it.

import { createHash, randomBytes } from 'node:crypto';



//===========================
// Types
//===========================

export interface OAuthConfig {
  clientId: string;
  clientSecret: string;
}

export interface Pkce {
  verifier: string;
  challenge: string;
}

export interface StoredToken {
  accessToken: string;
  refreshToken: string;
  expiresAt: number;
  scopes: string[];
}


//===========================
// Constants
//===========================

export const SCOPES = [
  'https://www.googleapis.com/auth/gmail.readonly',
  'https://www.googleapis.com/auth/gmail.insert',
  'https://www.googleapis.com/auth/gmail.modify',
  // What an automatic crash report is sent with -- see feedback/crash-controller.ts. The report
  // leaves from the mailbox on screen, so it needs the right to send as that account and
  // nothing more; gmail.compose would also let the app draft, which it never does.
  'https://www.googleapis.com/auth/gmail.send',
  'https://www.googleapis.com/auth/userinfo.email',
];

export const AUTH_ENDPOINT = 'https://accounts.google.com/o/oauth2/v2/auth';
export const TOKEN_ENDPOINT = 'https://oauth2.googleapis.com/token';
export const REVOKE_ENDPOINT = 'https://oauth2.googleapis.com/revoke';

export const REDIRECT_URI = 'http://127.0.0.1:47813/oauth2callback';


//===========================
// Exported functions
//===========================

/**
 * Generates a PKCE verifier and its challenge
 *
 * @param random injectable, so a test can fix the verifier
 * @returns the pair to carry through the flow
 */
export function pkce(random: (n: number) => Buffer = randomBytes): Pkce {
  const verifier = base64url(random(32));
  return { verifier, challenge: base64url(createHash('sha256').update(verifier).digest()) };
}

/**
 * Builds the consent URL the user is sent to
 *
 * @param opts loginHint preselects an account, scopes defaults to SCOPES
 * @returns the full authorization endpoint URL
 */
export function authUrl(opts: {
  clientId: string;
  challenge: string;
  loginHint?: string;
  scopes?: string[];
}): string {
  const q = new URLSearchParams({
    client_id: opts.clientId,
    redirect_uri: REDIRECT_URI,
    response_type: 'code',
    scope: (opts.scopes ?? SCOPES).join(' '),
    code_challenge: opts.challenge,
    code_challenge_method: 'S256',
    access_type: 'offline',
    prompt: 'consent',
    include_granted_scopes: 'true',
  });
  if (opts.loginHint) q.set('login_hint', opts.loginHint);
  return `${AUTH_ENDPOINT}?${q.toString()}`;
}

/**
 * Reads the loopback redirect the consent page ends on
 *
 * @param url the URL the navigation was intercepted at
 * @returns the code or the error, or null when this is not our redirect
 */
export function parseCallback(url: string): { code?: string; error?: string } | null {
  if (!url.startsWith(REDIRECT_URI)) return null;
  let params: URLSearchParams;
  try {
    params = new URL(url).searchParams;
  } catch {
    return { error: 'onleesbare redirect' };
  }
  const error = params.get('error');
  if (error) return { error };
  const code = params.get('code');
  return code ? { code } : { error: 'geen code in de redirect' };
}

/**
 * Tells whether the consent page ended on Google's own refusal, which never redirects back
 *
 * The path and not the status: a 429 or a 5xx from the sign-in host is no refusal, and the
 * error page itself answers 200.
 *
 * @param url the page that was navigated to
 * @returns true for Google's OAuth error page
 */
export function isConsentRefusal(url: string): boolean {
  let page: URL;
  try {
    page = new URL(url);
  } catch {
    return false;
  }
  if (page.hostname !== 'accounts.google.com') return false;
  return page.pathname.startsWith('/signin/oauth/error');
}

/**
 * Builds the form body that trades the code for tokens
 *
 * @param cfg
 * @param code
 * @param verifier the PKCE verifier the challenge was made from
 * @returns a urlencoded body
 */
export function codeExchangeBody(cfg: OAuthConfig, code: string, verifier: string): string {
  return new URLSearchParams({
    client_id: cfg.clientId,
    client_secret: cfg.clientSecret,
    code,
    code_verifier: verifier,
    grant_type: 'authorization_code',
    redirect_uri: REDIRECT_URI,
  }).toString();
}

/**
 * Builds the form body that refreshes an access token
 *
 * @param cfg
 * @param refreshToken
 * @returns a urlencoded body
 */
export function refreshBody(cfg: OAuthConfig, refreshToken: string): string {
  return new URLSearchParams({
    client_id: cfg.clientId,
    client_secret: cfg.clientSecret,
    refresh_token: refreshToken,
    grant_type: 'refresh_token',
  }).toString();
}

/**
 * Builds the form body that revokes a grant. Revoking the refresh token kills the
 * access tokens derived from it too.
 *
 * @param refreshToken
 * @returns a urlencoded body
 */
export function revokeBody(refreshToken: string): string {
  return new URLSearchParams({ token: refreshToken }).toString();
}

/**
 * Folds a token response onto what was already stored
 *
 * @param previous the token being refreshed, or null on first consent
 * @param json the token endpoint's response
 * @param now epoch ms, so expiry stays computable in a test
 * @returns the token to store, or the reason it cannot be built
 */
export function applyTokenResponse(
  previous: StoredToken | null,
  json: {
    access_token?: string;
    refresh_token?: string;
    expires_in?: number;
    scope?: string;
  },
  now: number,
): StoredToken | { error: string } {
  if (!json.access_token) return { error: 'geen access token in het antwoord' };
  const refreshToken = json.refresh_token ?? previous?.refreshToken ?? '';
  if (!refreshToken) {
    return { error: 'geen refresh token; opnieuw toestemming geven met prompt=consent' };
  }
  const lifetime = (json.expires_in ?? 3600) * 1000;
  return {
    accessToken: json.access_token,
    refreshToken,
    expiresAt: now + lifetime - 60_000,
    scopes: json.scope ? json.scope.split(' ') : previous?.scopes ?? [],
  };
}

/**
 * Tells whether a token has run out
 *
 * @param token
 * @param now epoch ms
 * @returns true once the stored expiry has passed
 */
export function isExpired(token: StoredToken, now: number): boolean {
  return now >= token.expiresAt;
}

// Longer than the five minutes between health checks, so a token is always renewed by the
// check before it runs out rather than by whichever API call finds it dead.
const RENEW_AHEAD_MS = 10 * 60 * 1000;

/**
 * Tells whether a token is close enough to its expiry to renew it now
 *
 * @param token
 * @param now epoch ms
 * @returns true within RENEW_AHEAD_MS of the stored expiry, and after it
 */
export function renewalDue(token: StoredToken, now: number): boolean {
  return now >= token.expiresAt - RENEW_AHEAD_MS;
}

/**
 * Tells whether a token still covers everything the app asks for
 *
 * @param token
 * @param wanted defaults to SCOPES, so widening that list invalidates tokens
 * @returns true when every wanted scope was granted
 */
export function hasScopes(token: StoredToken, wanted: string[] = SCOPES): boolean {
  return wanted.every((s) => token.scopes.includes(s));
}


//===========================
// Helper functions
//===========================

const base64url = (b: Buffer) => b.toString('base64url');
