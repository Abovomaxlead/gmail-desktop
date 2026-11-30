// Tests: Prefix collision detection — sequence and single-key conflicts.

import { expect, test } from 'vitest'
import { bindingsForScheme, hasPrefixCollision, type KeyChord } from '../src/renderer/src/lib/shortcuts'

const gmail = bindingsForScheme('gmail')

test('a single chord equal to an existing sequence-prefix chord collides (g)', () => {
  const keys: KeyChord = { key: 'g' }
  // 'g' is the prefix of the gotoInbox/gotoStarred/... sequences; use an
  // unrelated exceptAction so none of those bindings are excluded.
  expect(hasPrefixCollision(gmail, keys, 'compose')).toBe(true)
})

test('a single chord equal to an existing sequence-prefix chord collides (*)', () => {
  const keys: KeyChord = { key: '*' }
  // '*' is the prefix of the selectAll/selectNone/... sequences.
  expect(hasPrefixCollision(gmail, keys, 'compose')).toBe(true)
})

test('a free single chord with no sequence-prefix collision does not collide', () => {
  const keys: KeyChord = { key: 'y' }
  // 'y' is unbound entirely in the gmail table (neither single nor prefix).
  expect(hasPrefixCollision(gmail, keys, 'compose')).toBe(false)
})

test('a sequence whose first chord equals an existing single binding collides (e -> archive)', () => {
  const keys: [KeyChord, KeyChord] = [{ key: 'e' }, { key: 'x' }]
  // 'e' is bound as a single (archive) in gmail.
  expect(hasPrefixCollision(gmail, keys, 'compose')).toBe(true)
})

test('a sequence whose first chord has no single binding does not collide', () => {
  const keys: [KeyChord, KeyChord] = [{ key: 'h' }, { key: 'x' }]
  // 'h' is genuinely unbound as a single in the gmail table (not in the
  // table at all, single or prefix).
  expect(hasPrefixCollision(gmail, keys, 'compose')).toBe(false)
})

test('two sequences sharing a prefix are NOT flagged as a collision', () => {
  const keys: [KeyChord, KeyChord] = [{ key: 'g' }, { key: 'x' }]
  // gmail already has [g, i] (gotoInbox) etc. — sharing the 'g' prefix
  // between two sequences is normal and must not be flagged.
  expect(hasPrefixCollision(gmail, keys, 'compose')).toBe(false)
})
