// Tests: Settings utilities — signature formatting and padding values.

import { expect, test } from 'vitest'
import { appendSignature, densityPadding, SIGNATURE_SEPARATOR } from '../src/shared/settings'

test('densityPadding maps comfortable and compact to design values', () => {
  expect(densityPadding('comfortable')).toBe('10px 16px')
  expect(densityPadding('compact')).toBe('6px 12px')
})

test('appendSignature adds the exact "\\n\\n-- \\n" separator', () => {
  expect(SIGNATURE_SEPARATOR).toBe('\n\n-- \n')
  expect(appendSignature('', 'Sent from Gmail')).toBe('\n\n-- \nSent from Gmail')
  expect(appendSignature('Hi there', 'Luca')).toBe('Hi there\n\n-- \nLuca')
})

test('appendSignature adds no suffix when the signature is empty or blank', () => {
  expect(appendSignature('Hello', '')).toBe('Hello')
  expect(appendSignature('Hello', '   \n  ')).toBe('Hello')
  expect(appendSignature('', '')).toBe('')
})
