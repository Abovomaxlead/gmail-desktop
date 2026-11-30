// Tests: Unread badge — aggregation and text capping.

import { expect, test } from 'vitest'
import { aggregateUnreadBadge, badgeText } from '../src/renderer/src/lib/unreadBadge'

test('sums unread counts across accounts with badges enabled', () => {
  const accounts = [
    { id: 1, badgeEnabled: true },
    { id: 2, badgeEnabled: true },
  ]
  expect(aggregateUnreadBadge(accounts, { 1: 3, 2: 5 })).toBe(8)
})

test('excludes accounts with badgeEnabled=false from the aggregate', () => {
  const accounts = [
    { id: 1, badgeEnabled: true },
    { id: 2, badgeEnabled: false },
  ]
  expect(aggregateUnreadBadge(accounts, { 1: 3, 2: 5 })).toBe(3)
})

test('missing counts default to 0', () => {
  expect(aggregateUnreadBadge([{ id: 1, badgeEnabled: true }], {})).toBe(0)
})

test('all accounts opted out yields a zero aggregate', () => {
  const accounts = [
    { id: 1, badgeEnabled: false },
    { id: 2, badgeEnabled: false },
  ]
  expect(aggregateUnreadBadge(accounts, { 1: 3, 2: 5 })).toBe(0)
})

test('badgeText caps at 99+ and hides zero', () => {
  expect(badgeText(0)).toBe('')
  expect(badgeText(7)).toBe('7')
  expect(badgeText(99)).toBe('99')
  expect(badgeText(100)).toBe('99+')
  expect(badgeText(4213)).toBe('99+')
})
