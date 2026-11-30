// Tests: Label drag serialization — MIME type constant and payload round-trip encoding.

import { describe, it, expect } from 'vitest'
import { LABEL_TRANSFER_TYPE, labelDragData, parseLabelDrag } from '../src/renderer/src/lib/labelDrag'

describe('labelDrag helpers', () => {
  it('has the stable MIME type', () => {
    expect(LABEL_TRANSFER_TYPE).toBe('application/x-gmail-label')
  })
  it('round-trips a payload', () => {
    const data = labelDragData(1, 'Label_7', 'Klanten')
    expect(parseLabelDrag(data)).toEqual({ accountId: 1, labelId: 'Label_7', labelName: 'Klanten' })
  })
  it('returns null on malformed data', () => {
    expect(parseLabelDrag('')).toBeNull()
    expect(parseLabelDrag('not json')).toBeNull()
    expect(parseLabelDrag('{"accountId":1}')).toBeNull()
  })
})
