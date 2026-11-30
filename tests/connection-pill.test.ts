// Tests: Connection pill aggregation — reports connection status across accounts (PAUSED).

import { test } from 'vitest'

// PAUSED (uncommitted WIP): the connection pill is temporarily commented out in
// src/renderer/src/lib/connectionPill.ts and AccountSwitcher.tsx. This test
// can't import the commented-out module, so it's skipped for now. Un-skip it
// (restore the import + the four cases below) together with the pill code.
test.skip('connection pill — paused while connectionPill.ts is commented out', () => {})

// import { expect, test } from 'vitest'
// import { t } from '../src/renderer/src/i18n'
// import { aggregateConnectionPill } from '../src/renderer/src/lib/connectionPill'
//
// test('reports Active/green when all accounts are connected', () => {
//   expect(
//     aggregateConnectionPill([{ connectionState: 'connected' }, { connectionState: 'connected' }], t),
//   ).toEqual({ label: 'Active', color: '#1e8e3e' })
// })
//
// test('reports Active/green for an empty account list', () => {
//   expect(aggregateConnectionPill([], t)).toEqual({ label: 'Active', color: '#1e8e3e' })
// })
//
// test('reports Reconnect/amber when any account needs reconnect', () => {
//   expect(
//     aggregateConnectionPill([{ connectionState: 'connected' }, { connectionState: 'reconnect_needed' }], t),
//   ).toEqual({ label: 'Reconnect', color: '#b06000' })
// })
//
// test('reports Reconnect/amber when every account needs reconnect', () => {
//   expect(aggregateConnectionPill([{ connectionState: 'reconnect_needed' }], t)).toEqual({
//     label: 'Reconnect',
//     color: '#b06000',
//   })
// })
