/**
 * Tests for the outgoing attachment size arithmetic (shared/attachmentLimits.ts):
 * decoded size of a base64 payload, the running total, and the pre-read check
 * that refuses an attachment which would push the message past Gmail's limit.
 */
import { describe, expect, it } from 'vitest'
import {
  MAX_MESSAGE_BYTES,
  base64Bytes,
  remainingBytes,
  totalAttachmentBytes,
  wouldExceedLimit,
} from '../src/shared/attachmentLimits'

// A base64 payload of a given decoded byte length.
function payload(bytes: number): { contentBase64: string } {
  return { contentBase64: Buffer.alloc(bytes, 7).toString('base64') }
}

describe('base64Bytes', () => {
  it('is zero for an empty payload', () => {
    expect(base64Bytes('')).toBe(0)
  })

  it('matches the real decoded length across padding cases', () => {
    for (const n of [1, 2, 3, 4, 5, 100, 1023, 4096]) {
      expect(base64Bytes(Buffer.alloc(n).toString('base64'))).toBe(n)
    }
  })

  it('does not mistake the encoded length for the byte count', () => {
    const b64 = Buffer.alloc(3000).toString('base64')
    expect(b64.length).toBeGreaterThan(3000)
    expect(base64Bytes(b64)).toBe(3000)
  })
})

describe('totalAttachmentBytes', () => {
  it('is zero with no attachments', () => {
    expect(totalAttachmentBytes([])).toBe(0)
  })

  it('sums the decoded sizes', () => {
    expect(totalAttachmentBytes([payload(1000), payload(2500)])).toBe(3500)
  })
})

describe('remainingBytes', () => {
  it('is the whole budget for an empty draft', () => {
    expect(remainingBytes([])).toBe(MAX_MESSAGE_BYTES)
  })

  it('never goes negative', () => {
    expect(remainingBytes([payload(MAX_MESSAGE_BYTES + 1000)])).toBe(0)
  })
})

describe('wouldExceedLimit', () => {
  it('allows a file that fits', () => {
    expect(wouldExceedLimit([], [1024])).toBe(false)
  })

  it('allows a set that exactly fills the budget', () => {
    expect(wouldExceedLimit([], [MAX_MESSAGE_BYTES])).toBe(false)
  })

  it('refuses one byte over', () => {
    expect(wouldExceedLimit([], [MAX_MESSAGE_BYTES + 1])).toBe(true)
  })

  it('counts what the draft already carries', () => {
    const half = Math.floor(MAX_MESSAGE_BYTES / 2)
    expect(wouldExceedLimit([payload(half)], [half])).toBe(false)
    expect(wouldExceedLimit([payload(half)], [half + 2])).toBe(true)
  })

  it('sums a multi-file drop rather than checking each file alone', () => {
    const third = Math.floor(MAX_MESSAGE_BYTES / 3)
    expect(wouldExceedLimit([], [third, third, third + 10])).toBe(true)
  })

  it('allows an empty drop', () => {
    expect(wouldExceedLimit([payload(1000)], [])).toBe(false)
  })
})
