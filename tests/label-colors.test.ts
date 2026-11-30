// Tests: Gmail label color palette — maps Gmail colors to design pairs with text contrast.

import { describe, it, expect } from 'vitest'
import { GMAIL_LABEL_COLORS, gmailLabelColorPair } from '../src/shared/labelColors'

describe('gmailLabelColorPair', () => {
  it('maps a known background color to its Gmail bg/text pair', () => {
    expect(gmailLabelColorPair('#4a86e8')).toEqual({ backgroundColor: '#4a86e8', textColor: '#ffffff' })
    expect(gmailLabelColorPair('#fad165')).toEqual({ backgroundColor: '#fad165', textColor: '#000000' })
  })
  it('returns null for no color', () => {
    expect(gmailLabelColorPair(null)).toBeNull()
    expect(gmailLabelColorPair('')).toBeNull()
  })
  it('returns null for a background not in the Gmail palette', () => {
    expect(gmailLabelColorPair('#123456')).toBeNull()
  })
  it('every palette entry round-trips through the mapper', () => {
    for (const c of GMAIL_LABEL_COLORS) {
      expect(gmailLabelColorPair(c.bg)).toEqual({ backgroundColor: c.bg, textColor: c.text })
    }
  })
})
