// Tests: Settings storage — persistence and retrieval of app preferences.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { getSettings, setSettings, getSignatureCache, setSignatureCache } from '../src/main/store/settings'
import { DEFAULT_SETTINGS } from '../src/shared/settings'

test('getSettings returns defaults when the table is empty', () => {
  const db = openDb(':memory:')
  expect(getSettings(db)).toEqual(DEFAULT_SETTINGS)
})

test('set/get round-trips all setting kinds', () => {
  const db = openDb(':memory:')
  setSettings(db, {
    density: 'compact',
    paneRight: false,
    shortcuts: false,
    accent: 'purple',
    signature: 'Cheers,\nLuca',
    theme: 'dark',
    dnd: true,
    quietHours: { enabled: true, start: '21:00', end: '07:30' },
    notifyMarketing: true,
    sidebarCollapsed: true,
    autoStart: true,
    autoLoadImages: false,
    notifClick: 'focus',
    undoSendSeconds: 30,
    pageSize: 25,
    appLanguage: 'nl',
    shortcutScheme: 'outlook',
    shortcutOverrides: { gmail: { archive: { keys: { key: 'y' } } }, outlook: {} },
    uiScale: 125,
    paneLayout: 'bottom',
    listWidth: 'wide',
    sidebarWidth: 'narrow',
    readerWidth: 'comfortable',
    attachmentsPosition: 'bottom',
    hiddenSystemViews: ['spam', 'trash'],
    sidebarDensity: 'compact',
    inboxType: 'unread',
  })
  expect(getSettings(db)).toEqual({
    density: 'compact',
    paneRight: false,
    shortcuts: false,
    accent: 'purple',
    signature: 'Cheers,\nLuca',
    theme: 'dark',
    dnd: true,
    quietHours: { enabled: true, start: '21:00', end: '07:30' },
    notifyMarketing: true,
    sidebarCollapsed: true,
    autoStart: true,
    autoLoadImages: false,
    notifClick: 'focus',
    undoSendSeconds: 30,
    pageSize: 25,
    appLanguage: 'nl',
    shortcutScheme: 'outlook',
    shortcutOverrides: { gmail: { archive: { keys: { key: 'y' } } }, outlook: {} },
    uiScale: 125,
    paneLayout: 'bottom',
    listWidth: 'wide',
    sidebarWidth: 'narrow',
    readerWidth: 'comfortable',
    attachmentsPosition: 'bottom',
    hiddenSystemViews: ['spam', 'trash'],
    sidebarDensity: 'compact',
    inboxType: 'unread',
  })
})

test('shortcutScheme defaults to gmail and round-trips outlook', () => {
  const db = openDb(':memory:')
  expect(getSettings(db).shortcutScheme).toBe('gmail')
  setSettings(db, { shortcutScheme: 'outlook' })
  expect(getSettings(db).shortcutScheme).toBe('outlook')
})

test('a newly-added key never written to the store reads its default', () => {
  const db = openDb(':memory:')
  // Simulate a store populated before theme/dnd/quietHours existed: write
  // every other key, leave the new ones absent. getSettings must still
  // surface the defaults for them.
  setSettings(db, {
    density: 'compact',
    paneRight: false,
    shortcuts: false,
    accent: 'purple',
    signature: 'x',
  })
  expect(getSettings(db).theme).toBe(DEFAULT_SETTINGS.theme)
  expect(getSettings(db).dnd).toBe(DEFAULT_SETTINGS.dnd)
  expect(getSettings(db).quietHours).toEqual(DEFAULT_SETTINGS.quietHours)
  // undoSendSeconds/pageSize/appLanguage added after the store already existed.
  expect(getSettings(db).undoSendSeconds).toBe(DEFAULT_SETTINGS.undoSendSeconds)
  expect(getSettings(db).pageSize).toBe(DEFAULT_SETTINGS.pageSize)
  expect(getSettings(db).appLanguage).toBe(DEFAULT_SETTINGS.appLanguage)
  // shortcutScheme added after the store already existed (shortcut schemes Wave 1).
  expect(getSettings(db).shortcutScheme).toBe(DEFAULT_SETTINGS.shortcutScheme)
})

test('shortcutOverrides defaults to empty per-scheme maps and round-trips', () => {
  const db = openDb(':memory:')
  expect(getSettings(db).shortcutOverrides).toEqual({ gmail: {}, outlook: {} })
  setSettings(db, {
    shortcutOverrides: {
      gmail: { archive: { keys: { key: 'y' } }, snooze: { keys: null } },
      outlook: { moveTo: { keys: [{ key: 'g' }, { key: 'm' }] } },
    },
  })
  expect(getSettings(db).shortcutOverrides).toEqual({
    gmail: { archive: { keys: { key: 'y' } }, snooze: { keys: null } },
    outlook: { moveTo: { keys: [{ key: 'g' }, { key: 'm' }] } },
  })
})

test('shortcutOverrides falls back to the default when absent from an older store', () => {
  const db = openDb(':memory:')
  setSettings(db, { accent: 'red' }) // store predating the field
  expect(getSettings(db).shortcutOverrides).toEqual({ gmail: {}, outlook: {} })
})

test('setSettings is a partial upsert — untouched keys keep prior values', () => {
  const db = openDb(':memory:')
  setSettings(db, { accent: 'red' })
  setSettings(db, { density: 'compact' })
  const s = getSettings(db)
  expect(s.accent).toBe('red')
  expect(s.density).toBe('compact')
  expect(s.paneRight).toBe(DEFAULT_SETTINGS.paneRight) // still default
})

test('unknown keys in the table are tolerated', () => {
  const db = openDb(':memory:')
  db.prepare(`INSERT INTO settings (key, value) VALUES ('legacyThing', '"whatever"')`).run()
  setSettings(db, { accent: 'green' })
  expect(getSettings(db)).toEqual({ ...DEFAULT_SETTINGS, accent: 'green' })
})

test('signature cache round-trips per account and is null when unset', () => {
  const db = openDb(':memory:')
  expect(getSignatureCache(db, 7)).toBeNull()
  setSignatureCache(db, 7, 'Cheers,\nLuca')
  expect(getSignatureCache(db, 7)).toBe('Cheers,\nLuca')
  // Per-account: a different id is independent.
  expect(getSignatureCache(db, 8)).toBeNull()
  setSignatureCache(db, 8, 'Regards')
  expect(getSignatureCache(db, 7)).toBe('Cheers,\nLuca')
  // Overwrite.
  setSignatureCache(db, 7, '')
  expect(getSignatureCache(db, 7)).toBe('')
})

test('signature cache does not leak into the typed Settings struct', () => {
  const db = openDb(':memory:')
  setSignatureCache(db, 3, 'Server sig')
  // getSettings only reads known keys; the cache stays out of it.
  expect(getSettings(db)).toEqual(DEFAULT_SETTINGS)
})
