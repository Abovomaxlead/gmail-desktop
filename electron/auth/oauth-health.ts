// Which accounts need a Gmail link made, and how big the banner about it should be.
//
// Being named means moving mail does not work for that account until consent is given. The
// banner sits bottom-right and is sized to itself, because a view over the whole window would
// swallow every click meant for Gmail.

import type { AccountOAuthStatus, OAuthStatus } from '../../renderer/lib/oauth-status';
import type { ReconnectAccount } from '../../renderer/lib/reconnect';


//===========================
// Types
//===========================

export interface HealthInput {
  ownEmails: string[];
  hasToken: (email: string) => boolean;
  refreshFailed: (email: string) => boolean;
  /** Whether the stored token carries every scope this version of the app needs. False after a
   * release that added one, which is a thing only a fresh consent can fix -- a refresh returns
   * the scopes that were granted, never the ones that were not. */
  scopesComplete: (email: string) => boolean;
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}


//===========================
// Constants
//===========================

// A table rather than `status !== 'linked'`, so a new status has to say here whether the
// banner names it instead of being swept in by a default nobody chose. 'unlinked' is named
// because on a fresh install detection finds the accounts without asking for consent, and the
// banner is what asks. Which accounts are judged at all is account-targets.ts.
const NEEDS_RECONNECT: Record<OAuthStatus, boolean> = {
  linked: false,
  unlinked: true,
  expired: true,
  incomplete: true,
};

const WIDTH = 380;
const HEADER = 62;
const ROW = 46;
const PADDING = 14;
const MARGIN = 16;


//===========================
// Exported functions
//===========================

/**
 * The link state of every own account
 *
 * @param input
 * @returns one status per account, in the order they were given
 */
export function accountOAuthStatuses(input: HealthInput): AccountOAuthStatus[] {
  return input.ownEmails.map((email) => ({ email, status: statusFor(input, email) }));
}

// derived from the statuses rather than worked out again, so the banner and the panel
// cannot disagree about an account
/**
 * Which accounts the reconnect banner should name
 *
 * @param input
 * @returns one entry per account that needs consent; healthy ones are left out
 */
export function accountsNeedingReconnect(input: HealthInput): ReconnectAccount[] {
  return accountOAuthStatuses(input)
    .filter(({ status }) => NEEDS_RECONNECT[status])
    .map(({ email, status }) => ({ email, everLinked: status !== 'unlinked' }));
}

/**
 * Where the reconnect banner sits and how big it is
 *
 * @param win the window's content size
 * @param rows how many accounts the banner names
 * @returns bounds in the bottom-right corner, sized to the rows
 */
export function bannerBounds(win: { width: number; height: number }, rows: number): Rect {
  const width = Math.min(WIDTH, Math.max(240, win.width - MARGIN * 2));
  const wanted = HEADER + Math.max(1, rows) * ROW + PADDING;
  const height = Math.min(wanted, Math.max(120, Math.round(win.height * 0.6)));
  return {
    x: Math.max(0, win.width - width - MARGIN),
    y: Math.max(0, win.height - height - MARGIN),
    width,
    height,
  };
}


//===========================
// Helper functions
//===========================

/**
 * The link state of one account
 *
 * A missing token and a failed refresh are told apart because a list has to answer whether
 * this account was ever connected, while the banner only says something needs attention
 *
 * Precedence: never linked, then broken, then short of rights. A token that cannot be
 * refreshed is worth saying so about whatever its scopes were, and both are fixed by the same
 * consent -- so the order only decides which sentence the panel shows.
 *
 * @param input
 * @param email
 * @returns the status the panel and the banner both read
 * @private
 */
function statusFor(input: HealthInput, email: string): OAuthStatus {
  if (!input.hasToken(email)) return 'unlinked';
  if (input.refreshFailed(email)) return 'expired';
  if (!input.scopesComplete(email)) return 'incomplete';
  return 'linked';
}
