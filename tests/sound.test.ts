// Tests: Notification sounds — recipe coverage and playback.

import { expect, test } from 'vitest'
import { NOTIFY_SOUND_IDS } from '../src/shared/sound'
import { RECIPES, playSound } from '../src/renderer/src/lib/sound'

test('every non-none sound id has a synth recipe', () => {
  for (const id of NOTIFY_SOUND_IDS) {
    if (id === 'none') continue
    expect(RECIPES[id]).toBeDefined()
  }
})

test('playSound(none) is a no-op and never touches Web Audio', () => {
  // No AudioContext in the test env; 'none' must return before constructing one.
  expect(() => playSound('none')).not.toThrow()
})

test('playSound ignores an unknown id without touching Web Audio', () => {
  // A type/id added without a RECIPES entry must return before constructing
  // an AudioContext (absent in the test env), not throw on recipe.freqs.
  expect(() => playSound('bogus' as never)).not.toThrow()
})
