// Tests: Signature source resolution — server/cache/legacy fallback ladder.

import { describe, expect, test } from 'vitest'
import { resolveSignature } from '../src/shared/settings'

// Signature-source-resolution fallback ladder (design Decision 4): the editor
// shows the SERVER value when the account's scope is ok; when the server is
// unavailable (scope insufficient / not yet loaded → null) it falls back to
// the per-account CACHE; with no cache it falls back to the legacy GLOBAL
// signature, labelled "local only". An empty-STRING server value is a real
// answer ("no signature on the server") and wins — only null means "no server".
describe('resolveSignature', () => {
  test('server value present → source server', () => {
    expect(resolveSignature({ server: 'From Gmail', cache: 'cached', legacy: 'old' })).toEqual({
      value: 'From Gmail',
      source: 'server',
    })
  })

  test('empty-string server value still wins (server said "none")', () => {
    expect(resolveSignature({ server: '', cache: 'cached', legacy: 'old' })).toEqual({
      value: '',
      source: 'server',
    })
  })

  test('no server, cache present → source cache', () => {
    expect(resolveSignature({ server: null, cache: 'cached', legacy: 'old' })).toEqual({
      value: 'cached',
      source: 'cache',
    })
  })

  test('no server, empty-string cache still wins over legacy', () => {
    expect(resolveSignature({ server: null, cache: '', legacy: 'old' })).toEqual({
      value: '',
      source: 'cache',
    })
  })

  test('no server, no cache → source legacy', () => {
    expect(resolveSignature({ server: null, cache: null, legacy: 'old global' })).toEqual({
      value: 'old global',
      source: 'legacy',
    })
  })

  test('nothing anywhere → legacy empty string', () => {
    expect(resolveSignature({ server: null, cache: null, legacy: '' })).toEqual({
      value: '',
      source: 'legacy',
    })
  })
})
