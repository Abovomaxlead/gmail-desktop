/**
 * Notification sound playback via the Web Audio API. Defines short
 * synthesized tone "recipes" (no bundled audio assets) for each notify
 * sound id and plays them by scheduling oscillators/gain envelopes.
 */

import type { NotifySoundId } from '../../../shared/sound'

interface Recipe {
  type: OscillatorType
  freqs: number[]
  step: number // seconds between successive notes
  duration: number // per-note length in seconds
}

// Short, pleasant synthesized tones — no bundled audio assets, no licensing.
export const RECIPES: Record<Exclude<NotifySoundId, 'none'>, Recipe> = {
  chime: { type: 'sine', freqs: [880, 1318.5], step: 0.12, duration: 0.5 },
  ding: { type: 'sine', freqs: [1046.5], step: 0, duration: 0.6 },
  pop: { type: 'triangle', freqs: [660, 330], step: 0.05, duration: 0.16 },
}

let ctx: AudioContext | null = null
function audio(): AudioContext {
  if (!ctx) ctx = new AudioContext()
  return ctx
}

// Plays the tone for the given sound id. 'none' is a no-op. Safe to call
// repeatedly (each note gets its own oscillator, garbage-collected on stop).
export function playSound(id: NotifySoundId): void {
  if (id === 'none') return
  const recipe = RECIPES[id]
  // Guard a type/id added without a recipe — return before touching Web Audio.
  if (!recipe) return
  const ac = audio()
  if (ac.state === 'suspended') void ac.resume()
  recipe.freqs.forEach((freq, i) => {
    const start = ac.currentTime + i * recipe.step
    const osc = ac.createOscillator()
    const gain = ac.createGain()
    osc.type = recipe.type
    osc.frequency.value = freq
    gain.gain.setValueAtTime(0.0001, start)
    gain.gain.exponentialRampToValueAtTime(0.25, start + 0.01)
    gain.gain.exponentialRampToValueAtTime(0.0001, start + recipe.duration)
    osc.connect(gain).connect(ac.destination)
    osc.start(start)
    osc.stop(start + recipe.duration)
  })
}
