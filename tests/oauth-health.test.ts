// Which accounts need reconnecting, and the size of the reconnect banner.

import { describe, it, expect } from 'vitest';
import { accountOAuthStatuses, accountsNeedingReconnect, bannerBounds } from '../electron/auth/oauth-health';

const input = (over: Partial<Parameters<typeof accountsNeedingReconnect>[0]> = {}) => ({
  ownEmails: ['a@x.nl', 'b@x.nl'],
  hasToken: () => true,
  refreshFailed: () => false,
  scopesComplete: () => true,
  ...over,
});

const named = (email: string) => ({ email });

describe('accountsNeedingReconnect', () => {
  it('is empty when every account has a working token', () => {
    expect(accountsNeedingReconnect(input())).toEqual([]);
  });

  it('leaves out an account that never had a token, which the panel still calls unlinked', () => {
    const never = input({ hasToken: (e) => e !== 'b@x.nl' });
    expect(accountsNeedingReconnect(never)).toEqual([]);
    expect(accountOAuthStatuses(never)[1]).toEqual({ email: 'b@x.nl', status: 'unlinked' });
  });

  it('flags an account whose token lacks a scope', () => {
    expect(accountsNeedingReconnect(input({ scopesComplete: (e) => e !== 'b@x.nl' }))).toEqual([
      named('b@x.nl'),
    ]);
  });

  it('flags an account whose refresh failed', () => {
    expect(accountsNeedingReconnect(input({ refreshFailed: (e) => e === 'a@x.nl' }))).toEqual([
      named('a@x.nl'),
    ]);
  });

  it('flags several at once, in the order given', () => {
    expect(accountsNeedingReconnect(input({ refreshFailed: () => true }))).toEqual([
      named('a@x.nl'),
      named('b@x.nl'),
    ]);
  });

  it('reports an account once when both faults apply to it', () => {
    expect(
      accountsNeedingReconnect(input({ ownEmails: ['a@x.nl'], refreshFailed: () => true, scopesComplete: () => false })),
    ).toEqual([named('a@x.nl')]);
  });

  it('ignores accounts that are not listed as own (delegated mailboxes)', () => {
    expect(accountsNeedingReconnect(input({ ownEmails: [], refreshFailed: () => true }))).toEqual([]);
  });
});

describe('bannerBounds', () => {
  const win = { width: 1200, height: 820 };

  it('sits in the bottom right corner with a margin', () => {
    const b = bannerBounds(win, 1);
    expect(b.x + b.width).toBe(win.width - 16);
    expect(b.y + b.height).toBe(win.height - 16);
  });

  it('grows with the number of accounts', () => {
    expect(bannerBounds(win, 4).height).toBeGreaterThan(bannerBounds(win, 1).height);
  });

  it('never takes more than 60% of the window height', () => {
    expect(bannerBounds(win, 50).height).toBeLessThanOrEqual(Math.round(win.height * 0.6));
  });

  it('stays on screen in a narrow window', () => {
    const narrow = { width: 300, height: 400 };
    const b = bannerBounds(narrow, 2);
    expect(b.x).toBeGreaterThanOrEqual(0);
    expect(b.x + b.width).toBeLessThanOrEqual(narrow.width);
    expect(b.y).toBeGreaterThanOrEqual(0);
  });
});

// The status the accounts panel draws. The precedence is the part worth pinning down: a link
// that was never made outranks one that stopped working, which outranks one that is merely
// short of rights, because the panel has to answer whether this account was ever connected.
describe('accountOAuthStatuses', () => {
  const one = (over: Partial<Parameters<typeof accountOAuthStatuses>[0]> = {}) => ({
    ownEmails: ['a@x.nl'],
    hasToken: () => true,
    refreshFailed: () => false,
    scopesComplete: () => true,
    ...over,
  });
  const statusOf = (over: Partial<Parameters<typeof accountOAuthStatuses>[0]> = {}) =>
    accountOAuthStatuses(one(over))[0].status;

  it('is linked when the token works', () => {
    expect(statusOf()).toBe('linked');
  });

  it('is unlinked when no token was ever stored', () => {
    expect(statusOf({ hasToken: () => false })).toBe('unlinked');
  });

  it('is expired when the refresh failed', () => {
    expect(statusOf({ refreshFailed: () => true })).toBe('expired');
  });

  // A release that adds a scope leaves every stored token like this, and only a fresh consent
  // fixes it: a refresh returns the scopes that were granted, never the ones that were not.
  it('is incomplete when the token predates a scope the app now needs', () => {
    expect(statusOf({ scopesComplete: () => false })).toBe('incomplete');
  });

  it('prefers unlinked over expired', () => {
    expect(statusOf({ hasToken: () => false, refreshFailed: () => true })).toBe('unlinked');
  });

  it('prefers expired over incomplete, since one consent fixes both', () => {
    expect(statusOf({ refreshFailed: () => true, scopesComplete: () => false })).toBe('expired');
  });

  it('has one entry per own account, in the order given', () => {
    expect(accountOAuthStatuses(one({ ownEmails: ['b@x.nl', 'a@x.nl'] })).map((s) => s.email)).toEqual([
      'b@x.nl',
      'a@x.nl',
    ]);
  });

  // A delegated mailbox has no link of its own; it is reached through the account that
  // delegates it, and is never in ownEmails.
  it('says nothing at all about an account that is not its own', () => {
    expect(accountOAuthStatuses(one({ ownEmails: [] }))).toEqual([]);
  });
});

// The banner and the accounts panel must never disagree about the same account, which holds
// only while the reconnect list stays a projection of the statuses. Every combination of the
// three inputs is checked, which pins the mapping for every state they can produce. What
// catches a status nobody mapped is the total Record type on NEEDS_RECONNECT in
// electron/auth/oauth-health.ts, which turns the omission into a compile error there.
describe('accountsNeedingReconnect follows accountOAuthStatuses', () => {
  const bools = [true, false];
  const cases: Parameters<typeof accountsNeedingReconnect>[0][] = [];
  for (const token of bools)
    for (const failed of bools)
      for (const scopes of bools)
        cases.push({
          ownEmails: ['a@x.nl'],
          hasToken: () => token,
          refreshFailed: () => failed,
          scopesComplete: () => scopes,
        });

  it.each(cases.map((input, i) => ({ i, input })))(
    'case $i reports exactly what the statuses imply',
    ({ input }) => {
      const expected = accountOAuthStatuses(input)
        .filter((s) => s.status === 'expired' || s.status === 'incomplete')
        .map((s) => ({ email: s.email }));
      expect(accountsNeedingReconnect(input)).toEqual(expected);
    },
  );
});
