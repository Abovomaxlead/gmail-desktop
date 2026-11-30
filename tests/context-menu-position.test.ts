// Tests: Context menu positioning — flips left/up when menu would overflow viewport.

import { describe, it, expect } from 'vitest'
import { flipMenuPosition } from '../src/renderer/src/lib/contextMenu'

describe('flipMenuPosition', () => {
  it('opens at the cursor when it fits', () => {
    expect(flipMenuPosition(100, 100, 200, 300, 1000, 800)).toEqual({ left: 100, top: 100 })
  })
  it('flips left when it would overflow the right edge', () => {
    // 900 + 200 = 1100 > 1000 -> left = 900 - 200
    expect(flipMenuPosition(900, 100, 200, 300, 1000, 800)).toEqual({ left: 700, top: 100 })
  })
  it('flips up when it would overflow the bottom edge', () => {
    // 700 + 300 = 1000 > 800 -> top = 700 - 300
    expect(flipMenuPosition(100, 700, 200, 300, 1000, 800)).toEqual({ left: 100, top: 400 })
  })
  it('never positions above/left of zero', () => {
    expect(flipMenuPosition(10, 10, 200, 300, 100, 100)).toEqual({ left: 0, top: 0 })
  })
})
