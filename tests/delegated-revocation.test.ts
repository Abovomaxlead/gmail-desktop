// When the relay sweep may take a delegated mailbox away. Driven through the real sweep, so
// that what the relay actually answered is what reaches the verdict.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

const h = vi.hoisted(() => ({
  profiles: [] as Array<{ kind: string; email: string; ref: unknown }>,
  remove: vi.fn(),
  // requester address -> its access token; an account left out has none
  tokens: new Map<string, string>(),
}));

vi.mock('electron', () => ({ nativeTheme: { shouldUseDarkColors: false } }));
vi.mock('../electron/core/runtime', () => ({
  colorForEmail: () => '#000000',
  colors: { get: () => undefined },
  currentLocale: () => 'nl',
  delegated: { list: () => [{ email: 'projectteam@media.nl', mailUrl: null }], remove: h.remove },
  hidden: null,
  keyOf: (p: { email: string }) => p.email,
  manager: { discardView: () => undefined },
  oauthTokens: {},
  prefs: null,
  profiles: h.profiles,
}));
vi.mock('../electron/core/broadcast', () => ({ pushHidden: vi.fn(), pushProfiles: vi.fn() }));
vi.mock('../electron/push/mail-sync-controller', () => ({ startMailSync: vi.fn(), stopMailboxSync: vi.fn() }));
vi.mock('../electron/notify/notify-log', () => ({ notifyLog: vi.fn() }));
vi.mock('../electron/auth/oauth-config', () => ({
  oauthConfig: () => ({}),
  delegatedMailboxesUrl: () => null,
  delegatedTokenUrl: () => 'https://relay.example/delegated/token',
}));
vi.mock('../electron/auth/mailbox-token', () => ({
  requestersInOrder: () => h.profiles.filter((p) => p.kind === 'authuser'),
}));
vi.mock('../electron/auth/oauth-flow', () => ({
  accessTokenFor: async (_cfg: unknown, _store: unknown, email: string) => h.tokens.get(email) ?? null,
}));
vi.mock('../electron/windows/view-surfaces', () => ({ syncCalendarViews: vi.fn(), warmAccount: vi.fn() }));
vi.mock('../electron/windows/view-crash-page', () => ({ delegatedLostText: vi.fn(), viewCrashUrl: vi.fn() }));
vi.mock('../electron/windows/switcher-reader', () => ({ readSwitcher: vi.fn() }));

const NOT_A_DELEGATE = 'requester is not an accepted delegate of target';

/** The relay refusing with 403, worded per requester token */
function relayRefuses(reasons: Record<string, string>) {
  vi.stubGlobal('fetch', async (_url: string, init: { headers: { authorization: string } }) => {
    const token = init.headers.authorization.replace('Bearer ', '');
    return { ok: false, status: 403, json: async () => ({ error: reasons[token] }) };
  });
}

function ownAccounts(...emails: string[]) {
  h.profiles.push(...emails.map((email, index) => ({ kind: 'authuser', email, ref: { kind: 'authuser', index } })));
}

async function sweep() {
  const { maybeStartDelegatedApiScan } = await import('../electron/delegation/delegated-controller');
  maybeStartDelegatedApiScan();
  await vi.advanceTimersByTimeAsync(0);
}

describe('the relay sweep on a refused delegated token', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.resetModules();
    h.profiles.length = 0;
    h.tokens.clear();
    h.remove.mockClear();
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it('keeps the mailbox when a private account is refused and the work account has no token', async () => {
    ownAccounts('luca@abovomaxlead.nl', 'luca@gmail.com');
    h.tokens.set('luca@gmail.com', 'private');
    relayRefuses({ private: 'this account may not use the relay' });
    await sweep();
    expect(h.remove).not.toHaveBeenCalled();
  });

  it('keeps a mailbox whose domain the relay does not serve', async () => {
    ownAccounts('luca@abovomaxlead.nl');
    h.tokens.set('luca@abovomaxlead.nl', 'work');
    relayRefuses({ work: 'target is outside the served domains' });
    await sweep();
    expect(h.remove).not.toHaveBeenCalled();
  });

  it('removes it when every usable requester is told it is not a delegate', async () => {
    ownAccounts('a@abovomaxlead.nl', 'b@abovomaxlead.nl', 'c@abovomaxlead.nl');
    h.tokens.set('a@abovomaxlead.nl', 'a').set('b@abovomaxlead.nl', 'b');
    relayRefuses({ a: NOT_A_DELEGATE, b: NOT_A_DELEGATE });
    await sweep();
    expect(h.remove).toHaveBeenCalledWith('projectteam@media.nl');
  });
});
