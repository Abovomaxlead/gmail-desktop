// Tests: Hash-based color assignment — deterministically maps email addresses to palette colors.

import { expect, test } from 'vitest'
import { hashColor } from '../src/renderer/src/lib/hashColor'

// Palette ported verbatim from docs/design/Gmail.dc.html (Component.hashColor).
const PALETTE = ['#0b57d0', '#188038', '#a142f4', '#e8710a', '#d93025', '#12a4af', '#c5221f', '#1a73e8']

test('returns a color from the design palette', () => {
  expect(PALETTE).toContain(hashColor('Ada Lovelace<ada@example.com>'))
})

test('is deterministic for the same input', () => {
  expect(hashColor('sender@example.com')).toBe(hashColor('sender@example.com'))
})

test('varies across different inputs (not a constant)', () => {
  const colors = new Set(
    ['a@a.com', 'b@b.com', 'c@c.com', 'd@d.com', 'e@e.com', 'f@f.com', 'g@g.com', 'h@h.com'].map(hashColor),
  )
  expect(colors.size).toBeGreaterThan(1)
})
