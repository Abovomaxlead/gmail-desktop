// Tests: label color names — maps each Gmail palette bg to a localized display
// name, so pickers can show a swatch + readable name instead of a raw hex code.

import { describe, it, expect } from 'vitest'
import { labelColorName } from '../src/renderer/src/lib/labelColorNames'
import { GMAIL_LABEL_COLORS } from '../src/shared/labelColors'
import { t } from '../src/renderer/src/i18n'

describe('labelColorName', () => {
  it('returns a readable English name for a known palette color', () => {
    expect(labelColorName('#4a86e8', t)).toBe('Blue')
    expect(labelColorName('#fb4c2f', t)).toBe('Red')
    expect(labelColorName('#43d692', t)).toBe('Mint')
  })

  it('names every palette entry (never falls back to the raw hex)', () => {
    for (const c of GMAIL_LABEL_COLORS) {
      const name = labelColorName(c.bg, t)
      expect(name).not.toBe(c.bg)
      expect(name.length).toBeGreaterThan(0)
    }
  })

  it('falls back to the raw hex for a color outside the palette', () => {
    expect(labelColorName('#123456', t)).toBe('#123456')
  })
})
