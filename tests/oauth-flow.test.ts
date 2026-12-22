// Access tokens and forced refreshes. oauth-flow.ts requires `electron` lazily inside
// postForm, which vi.mock cannot reach, so the test fills Node's CJS cache instead.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import type { BrowserWindow } from 'electron';
import { accessTokenFor, forceRefresh, connectAccount, grantRejected } from '../electron/auth/oauth-flow';
import type { OAuthConfig, StoredToken } from '../electron/auth/google-oauth';
import type { OAuthStore } from '../electron/auth/oauth-store';

const ELECTRON_ID = require.resolve('electron');
let realElectron: NodeJS.Module | undefined;

let respond: ((json: unknown, statusCode?: number) => void) | null = null;
let failRequest: ((err: Error) => void) | null = null;

type Handler = (...args: unknown[]) => void;

let requestCount = 0;

const fakeNet = {
  request: () => {
    requestCount++;
    const reqHandlers = new Map<string, Handler>();
    respond = (json, statusCode = 200) => {
      const resHandlers = new Map<string, Handler>();
      const res = {
        statusCode,
        on: (event: string, fn: Handler) => resHandlers.set(event, fn),
      };
      reqHandlers.get('response')?.(res);
      resHandlers.get('data')?.(Buffer.from(JSON.stringify(json), 'utf8'));
      resHandlers.get('end')?.();
    };
    failRequest = (err) => reqHandlers.get('error')?.(err);
    return {
      setHeader: () => undefined,
      on: (event: string, fn: Handler) => reqHandlers.set(event, fn),
      write: () => undefined,
      end: () => undefined,
    };
  },
};

// A stand-in for the WebContentsView consentCode attaches over the window; tests reach it
// through `createdViews` and fire the events consentCode listens for.
class FakeWebContents {
  private handlers = new Map<string, Handler[]>();
  loadURL = vi.fn(() => nextLoad);
  close = vi.fn();
  focus = vi.fn();
  private destroyed = false;

  constructor() {
    this.on('destroyed', () => {
      this.destroyed = true;
    });
  }

  on(event: string, fn: Handler): void {
    const fns = this.handlers.get(event) ?? [];
    fns.push(fn);
    this.handlers.set(event, fns);
  }

  emit(event: string, ...args: unknown[]): void {
    for (const fn of this.handlers.get(event) ?? []) fn(...args);
  }

  isDestroyed(): boolean {
    return this.destroyed;
  }
}

class FakeWebContentsView {
  webContents = new FakeWebContents();
  setBounds(): void {}
  constructor() {
    createdViews.push(this);
    this.webContents.on('destroyed', () => {
      (this as { webContents?: FakeWebContents }).webContents = undefined;
    });
  }
}

let createdViews: FakeWebContentsView[] = [];

// what the next view's loadURL answers with; set before connectAccount to hold the load open
let nextLoad: Promise<void> = Promise.resolve();


beforeEach(() => {
  realElectron = require.cache[ELECTRON_ID];
  require.cache[ELECTRON_ID] = {
    id: ELECTRON_ID,
    filename: ELECTRON_ID,
    loaded: true,
    exports: { net: fakeNet, WebContentsView: FakeWebContentsView },
  } as unknown as NodeJS.Module;
  respond = null;
  nextLoad = Promise.resolve();
  requestCount = 0;
  createdViews = [];
});

afterEach(() => {
  if (realElectron) require.cache[ELECTRON_ID] = realElectron;
  else delete require.cache[ELECTRON_ID];
});

const NOW = 1_800_000_000_000;
const cfg: OAuthConfig = { clientId: 'cid', clientSecret: 'secret' };

const expired = (): StoredToken => ({
  accessToken: 'oud',
  refreshToken: 'RT',
  expiresAt: NOW - 1,
  scopes: ['a'],
});

function fakeStore(initial: Record<string, StoredToken>) {
  const map = new Map(Object.entries(initial));
  const written: string[] = [];
  const store = {
    get: (email: string) => map.get(email),
    set: (email: string, token: StoredToken) => {
      written.push(email);
      map.set(email, token);
    },
    remove: (email: string) => map.delete(email),
  };
  return { store: store as unknown as OAuthStore, map, written };
}

describe('connectAccount', () => {
  it('settles with an error and detaches the view when the consent page fails to load', async () => {
    const { store, written } = fakeStore({});
    const removeChildView = vi.fn();
    const win = {
      getContentSize: () => [800, 600],
      contentView: { addChildView: vi.fn(), removeChildView },
    } as unknown as BrowserWindow;

    const pending = connectAccount(win, 'persist:test', cfg, store, 'luca@abovomaxlead.nl', NOW);
    expect(createdViews).toHaveLength(1);
    const view = createdViews[0];
    // no network/DNS: the main frame fails before will-navigate or will-redirect ever fire
    view.webContents.emit('did-fail-load', {}, -105, 'ERR_NAME_NOT_RESOLVED', 'https://x', true);

    const result = await pending;
    expect(result.ok).toBe(false);
    expect(removeChildView).toHaveBeenCalledWith(view);
    expect(view.webContents.close).toHaveBeenCalled();
    expect(written).toEqual([]);
  });

  it('ignores a sub-frame load failure and still detaches on the real settlement', async () => {
    const { store } = fakeStore({});
    const removeChildView = vi.fn();
    const win = {
      getContentSize: () => [800, 600],
      contentView: { addChildView: vi.fn(), removeChildView },
    } as unknown as BrowserWindow;

    const pending = connectAccount(win, 'persist:test', cfg, store, 'luca@abovomaxlead.nl', NOW);
    const view = createdViews[0];
    const contents = view.webContents;
    view.webContents.emit('did-fail-load', {}, -105, 'ERR_NAME_NOT_RESOLVED', 'https://ads.example', false);
    contents.emit('destroyed');

    const result = await pending;
    expect(result.ok).toBe(false);
    expect(removeChildView).toHaveBeenCalledWith(view);
  });
});

// Google refuses some clients on a page of its own and never redirects back, and the view
// lies over the whole window.
describe('connectAccount on a consent page that never redirects', () => {
  function start() {
    const { store, written } = fakeStore({});
    const removeChildView = vi.fn();
    const win = {
      getContentSize: () => [800, 600],
      contentView: { addChildView: vi.fn(), removeChildView },
    } as unknown as BrowserWindow;
    const result = connectAccount(win, 'persist:test', cfg, store, 'luca@abovomaxlead.nl', NOW);
    const view = createdViews[createdViews.length - 1];
    return { view, removeChildView, written, result };
  }

  const key = (contents: FakeWebContents, name: string) =>
    contents.emit('before-input-event', { preventDefault: () => undefined }, { type: 'keyDown', key: name });

  it('ends and closes the view on its OAuth error page', async () => {
    const { view, removeChildView, written, result } = start();
    view.webContents.emit('did-navigate', {}, 'https://accounts.google.com/signin/oauth/error?authError=x', 200);
    await expect(result).resolves.toEqual({ ok: false, error: 'Google weigerde de toestemming' });
    expect(removeChildView).toHaveBeenCalledWith(view);
    expect(view.webContents.close).toHaveBeenCalled();
    expect(written).toEqual([]);
  });

  it('is cancelled with Escape, even while the page is still loading', async () => {
    nextLoad = new Promise<void>(() => undefined);
    const { view, removeChildView, result } = start();
    key(view.webContents, 'Escape');
    await expect(result).resolves.toEqual({ ok: false, error: 'geannuleerd' });
    expect(removeChildView).toHaveBeenCalledWith(view);
    expect(view.webContents.close).toHaveBeenCalled();
  });

  it('sees the error page Google moves to without a page load, in the main frame only', async () => {
    const { view, removeChildView, result } = start();
    const url = 'https://accounts.google.com/signin/oauth/error/v2?authError=x';
    view.webContents.emit('did-navigate-in-page', {}, url, false);
    expect(removeChildView).not.toHaveBeenCalled();
    view.webContents.emit('did-navigate-in-page', {}, url, true);
    await expect(result).resolves.toEqual({ ok: false, error: 'Google weigerde de toestemming' });
  });

  it('returns a result when the view is destroyed under it', async () => {
    const { view, removeChildView, written, result } = start();
    view.webContents.emit('destroyed');
    await expect(result).resolves.toEqual({ ok: false, error: 'toestemmingsvenster gesloten' });
    expect(removeChildView).toHaveBeenCalledWith(view);
    expect(written).toEqual([]);
  });

  it.each([
    [
      'Cancel on the consent page',
      (c: FakeWebContents) =>
        c.emit('will-redirect', { preventDefault: () => undefined }, 'http://127.0.0.1:47813/oauth2callback?error=access_denied'),
    ],
    ['a failed load', (c: FakeWebContents) => c.emit('did-fail-load', {}, -105, 'x', 'https://x', true)],
  ])('does not call %s a refusal', async (_name, act) => {
    const { view, result } = start();
    act(view.webContents);
    await expect(result).resolves.toMatchObject({ ok: false });
  });

  it('ends with an error on a timeout', async () => {
    vi.useFakeTimers();
    try {
      const { result } = start();
      await vi.advanceTimersByTimeAsync(2 * 60 * 1000);
      await expect(result).resolves.toEqual({ ok: false, error: 'toestemmingsvenster verlopen' });
    } finally {
      vi.useRealTimers();
    }
  });

  it('stays open on the sign-in pages and on other keys', async () => {
    const { view, removeChildView, result } = start();
    view.webContents.emit('did-navigate', {}, 'https://accounts.google.com/signin/oauth/consent', 200);
    view.webContents.emit('did-navigate', {}, 'https://sso.example.com/signin/oauth/error', 200);
    for (const status of [403, 429, 503]) {
      view.webContents.emit('did-navigate', {}, 'https://accounts.google.com/o/oauth2/v2/auth', status);
    }
    key(view.webContents, 'a');
    expect(removeChildView).not.toHaveBeenCalled();
    key(view.webContents, 'Escape');
    await result;
  });
});

describe('connectAccount outside the work domains', () => {
  // No window: reaching the consent view would throw on it
  const noWindow = null as unknown as BrowserWindow;

  it('refuses an account without a token before opening consent', async () => {
    const { store, written } = fakeStore({});
    const result = await connectAccount(noWindow, 'persist:test', cfg, store, 'luca@gmail.com', NOW);
    expect(result).toMatchObject({ ok: false, error: expect.stringContaining('@maxlead.com') });
    expect(written).toEqual([]);
  });

  it('lets an account that holds a token reconnect', async () => {
    const { store } = fakeStore({ 'luca@gmail.com': expired() });
    const win = {
      getContentSize: () => [800, 600],
      contentView: { addChildView: vi.fn(), removeChildView: vi.fn() },
    } as unknown as BrowserWindow;
    const result = connectAccount(win, 'persist:test', cfg, store, 'luca@gmail.com', NOW);
    createdViews[createdViews.length - 1].webContents.emit('destroyed');
    await expect(result).resolves.toEqual({ ok: false, error: 'toestemmingsvenster gesloten' });
  });
});

describe('accessTokenFor', () => {
  it('slaat het verlengde token op zolang het account gekoppeld blijft', async () => {
    const { store, map, written } = fakeStore({ 'a@x.nl': expired() });
    const pending = accessTokenFor(cfg, store, 'a@x.nl', NOW);
    respond!({ access_token: 'nieuw', expires_in: 3600 });
    await expect(pending).resolves.toBe('nieuw');
    expect(written).toEqual(['a@x.nl']);
    expect(map.get('a@x.nl')?.accessToken).toBe('nieuw');
  });

  it('schrijft niets terug als het account tijdens de verlenging verwijderd is', async () => {
    const { store, map, written } = fakeStore({ 'a@x.nl': expired() });
    const pending = accessTokenFor(cfg, store, 'a@x.nl', NOW);
    store.remove('a@x.nl');
    respond!({ access_token: 'nieuw', expires_in: 3600 });
    await expect(pending).resolves.toBeNull();
    expect(written).toEqual([]);
    expect(map.has('a@x.nl')).toBe(false);
  });

  it('coalesces two concurrent callers into one refresh request and one store write', async () => {
    const { store, map, written } = fakeStore({ 'a@x.nl': expired() });
    const first = accessTokenFor(cfg, store, 'a@x.nl', NOW);
    const second = accessTokenFor(cfg, store, 'a@x.nl', NOW);
    expect(requestCount).toBe(1);
    respond!({ access_token: 'nieuw', expires_in: 3600 });
    await expect(first).resolves.toBe('nieuw');
    await expect(second).resolves.toBe('nieuw');
    expect(requestCount).toBe(1);
    expect(written).toEqual(['a@x.nl']);
    expect(map.get('a@x.nl')?.accessToken).toBe('nieuw');
  });

  it('refreshes again on a later expiry once the in-flight request has settled', async () => {
    const { store, map } = fakeStore({ 'a@x.nl': expired() });
    const first = accessTokenFor(cfg, store, 'a@x.nl', NOW);
    respond!({ access_token: 'eerste', expires_in: 3600 });
    await expect(first).resolves.toBe('eerste');

    map.set('a@x.nl', expired());
    const second = accessTokenFor(cfg, store, 'a@x.nl', NOW);
    expect(requestCount).toBe(2);
    respond!({ access_token: 'tweede', expires_in: 3600 });
    await expect(second).resolves.toBe('tweede');
  });
});

describe('forceRefresh', () => {
  it('slaat het verlengde token op zolang het account gekoppeld blijft', async () => {
    const { store, map, written } = fakeStore({ 'a@x.nl': expired() });
    const pending = forceRefresh(cfg, store, 'a@x.nl', NOW);
    respond!({ access_token: 'nieuw', expires_in: 3600 });
    await expect(pending).resolves.toBe('nieuw');
    expect(written).toEqual(['a@x.nl']);
    expect(map.get('a@x.nl')?.accessToken).toBe('nieuw');
  });

  it('schrijft niets terug als het account tijdens de verlenging verwijderd is', async () => {
    const { store, map, written } = fakeStore({ 'a@x.nl': expired() });
    const pending = forceRefresh(cfg, store, 'a@x.nl', NOW);
    store.remove('a@x.nl');
    respond!({ access_token: 'nieuw', expires_in: 3600 });
    await expect(pending).resolves.toBeNull();
    expect(written).toEqual([]);
    expect(map.has('a@x.nl')).toBe(false);
  });
});

describe('a refresh that fails', () => {
  it('counts as a dead link only when Google refuses the grant', async () => {
    const { store } = fakeStore({ 'dood@x.nl': expired() });
    const pending = accessTokenFor(cfg, store, 'dood@x.nl', NOW);
    respond!({ error: 'invalid_grant', error_description: 'Token has been expired or revoked.' }, 400);
    await expect(pending).resolves.toBeNull();
    expect(grantRejected('dood@x.nl')).toBe(true);
  });

  it('is no dead link when there is no network, as just after waking from sleep', async () => {
    const { store } = fakeStore({ 'offline@x.nl': expired() });
    const pending = accessTokenFor(cfg, store, 'offline@x.nl', NOW);
    failRequest!(new Error('net::ERR_INTERNET_DISCONNECTED'));
    await expect(pending).resolves.toBeNull();
    expect(grantRejected('offline@x.nl')).toBe(false);
  });

  it('is no dead link when Google has a bad moment', async () => {
    const { store } = fakeStore({ 'storing@x.nl': expired() });
    const pending = accessTokenFor(cfg, store, 'storing@x.nl', NOW);
    respond!({ error: 'backend_error' }, 503);
    await expect(pending).resolves.toBeNull();
    expect(grantRejected('storing@x.nl')).toBe(false);
  });

  it('stops counting as dead once a refresh succeeds again', async () => {
    const { store, map } = fakeStore({ 'terug@x.nl': expired() });
    const first = accessTokenFor(cfg, store, 'terug@x.nl', NOW);
    respond!({ error: 'invalid_grant' }, 400);
    await first;
    expect(grantRejected('terug@x.nl')).toBe(true);

    map.set('terug@x.nl', expired());
    const second = accessTokenFor(cfg, store, 'terug@x.nl', NOW);
    respond!({ access_token: 'nieuw', expires_in: 3600 });
    await expect(second).resolves.toBe('nieuw');
    expect(grantRejected('terug@x.nl')).toBe(false);
  });
});
