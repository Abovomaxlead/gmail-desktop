// Tests: Contact suggestion merge — merges local and directory contacts with deduplication.

import { expect, test } from 'vitest'
import { mergeSuggestions } from '../src/renderer/src/lib/mergeSuggestions'
import type { ContactSuggestion, DirectoryPerson } from '../src/shared/types'

const local = (
  email: string,
  name: string | null = null,
  count = 1,
  photoUrl: string | null = null,
): ContactSuggestion => ({
  email,
  name,
  count,
  lastUsedAt: 1000,
  photoUrl,
})
const dir = (email: string, name: string | null = null, photoUrl: string | null = null): DirectoryPerson => ({
  email,
  name,
  photoUrl,
})

test('empty inputs merge to empty', () => {
  expect(mergeSuggestions([], [])).toEqual([])
})

test('local-only passes through untouched, order preserved', () => {
  const l = [local('a@corp.com', 'Ann', 3), local('b@corp.com', 'Bob', 1)]
  expect(mergeSuggestions(l, [])).toEqual(l)
})

test('directory-only entries become suggestions with zero usage stats', () => {
  expect(mergeSuggestions([], [dir('c@corp.com', 'Cee')])).toEqual([
    { email: 'c@corp.com', name: 'Cee', count: 0, lastUsedAt: 0, photoUrl: null },
  ])
})

test('every local row precedes every directory-only row', () => {
  const merged = mergeSuggestions([local('z@corp.com', 'Zed')], [dir('a@corp.com', 'Ann')])
  expect(merged.map((s) => s.email)).toEqual(['z@corp.com', 'a@corp.com'])
})

test('dedupe is case-insensitive by email and local wins', () => {
  const merged = mergeSuggestions(
    [local('ann@corp.com', 'Ann History', 5)],
    [dir('Ann@Corp.com', 'Ann Directory')],
  )
  expect(merged).toEqual([local('ann@corp.com', 'Ann History', 5)])
})

test('directory emails are lowercased to match the local convention', () => {
  expect(mergeSuggestions([], [dir('Bob@Corp.com', 'Bob')])).toEqual([
    { email: 'bob@corp.com', name: 'Bob', count: 0, lastUsedAt: 0, photoUrl: null },
  ])
})

test('duplicate directory entries collapse to the first', () => {
  const merged = mergeSuggestions([], [dir('a@corp.com', 'Ann'), dir('A@CORP.com', 'Ann Alias')])
  expect(merged).toEqual([{ email: 'a@corp.com', name: 'Ann', count: 0, lastUsedAt: 0, photoUrl: null }])
})

test('relative order within each source is preserved', () => {
  const merged = mergeSuggestions(
    [local('l1@x.com'), local('l2@x.com')],
    [dir('d1@x.com'), dir('d2@x.com')],
  )
  expect(merged.map((s) => s.email)).toEqual(['l1@x.com', 'l2@x.com', 'd1@x.com', 'd2@x.com'])
})

test('directory photoUrl is carried onto appended (directory-only) rows', () => {
  const merged = mergeSuggestions([], [dir('c@corp.com', 'Cee', 'https://lh3.googleusercontent.com/a/c')])
  expect(merged).toEqual([
    { email: 'c@corp.com', name: 'Cee', count: 0, lastUsedAt: 0, photoUrl: 'https://lh3.googleusercontent.com/a/c' },
  ])
})

test('a local row is enriched with the directory photoUrl on a dedupe match', () => {
  const merged = mergeSuggestions(
    [local('ann@corp.com', 'Ann History', 5)],
    [dir('Ann@Corp.com', 'Ann Directory', 'https://lh3.googleusercontent.com/a/ann')],
  )
  expect(merged).toEqual([local('ann@corp.com', 'Ann History', 5, 'https://lh3.googleusercontent.com/a/ann')])
})

test('a local row without a directory match keeps its (null) photoUrl', () => {
  const merged = mergeSuggestions([local('z@corp.com', 'Zed')], [dir('a@corp.com', 'Ann', 'https://x/a')])
  expect(merged[0].photoUrl).toBeNull()
})

test('a local row that already has a photoUrl is not overwritten by a directory match without one', () => {
  const merged = mergeSuggestions(
    [local('ann@corp.com', 'Ann History', 5, 'https://existing/ann')],
    [dir('ann@corp.com', 'Ann Directory', null)],
  )
  expect(merged[0].photoUrl).toBe('https://existing/ann')
})
