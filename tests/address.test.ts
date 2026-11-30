// Tests: Email address utilities — extract, display, and split address strings.

import { expect, test } from 'vitest'
import { displayName, emailOf, formatAddress, splitAddresses } from '../src/shared/address'

test('displayName prefers the name part', () => {
  expect(displayName('"Ada Lovelace" <ada@example.com>')).toBe('Ada Lovelace')
  expect(displayName('Ada Lovelace <ada@example.com>')).toBe('Ada Lovelace')
  expect(displayName('ada@example.com')).toBe('ada@example.com')
})

test('emailOf extracts and lowercases the address', () => {
  expect(emailOf('"Ada" <ADA@Example.com>')).toBe('ada@example.com')
  expect(emailOf('ada@example.com')).toBe('ada@example.com')
})

test('splitAddresses splits a comma-separated header', () => {
  expect(splitAddresses('a@x.com, "B" <b@x.com>,c@x.com')).toEqual(['a@x.com', '"B" <b@x.com>', 'c@x.com'])
  expect(splitAddresses('')).toEqual([])
})

test('formatAddress builds a display-name form', () => {
  expect(formatAddress({ name: 'Ada Lovelace', email: 'ada@example.com' })).toBe('Ada Lovelace <ada@example.com>')
  expect(formatAddress({ email: 'ada@example.com' })).toBe('ada@example.com')
  expect(formatAddress({ name: '   ', email: 'ada@example.com' })).toBe('ada@example.com')
})

test('formatAddress quotes a name that would break the address parse', () => {
  expect(formatAddress({ name: 'Lovelace, Ada', email: 'ada@example.com' })).toBe('"Lovelace, Ada" <ada@example.com>')
  expect(formatAddress({ name: 'Ada "Countess"', email: 'ada@example.com' })).toBe(
    '"Ada \\"Countess\\"" <ada@example.com>',
  )
})
