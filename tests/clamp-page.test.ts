// Tests: Page clamping logic — adjusts page number when total shrinks below current offset.

import { expect, test } from 'vitest'
import { clampPage } from '../src/shared/types'

// Review finding: after a bulk action shrinks a view's total below the
// current offset, nothing clamped the page — pageLabel could read
// "101–30 of 30" and the list would render empty. clampPage is the pure
// decision: given the page the caller is holding, the total the store just
// reported, and the page size, return the page that should actually be
// shown (the last non-empty page, or 0 when the view is empty).

test('in-range page is left unchanged', () => {
  expect(clampPage(0, 100, 50)).toBe(0)
  expect(clampPage(1, 150, 50)).toBe(1) // page 1 covers 51-100 of 150: still valid
  expect(clampPage(2, 101, 50)).toBe(2) // page 2 covers 101-101 of 101: still valid
})

test('out-of-range page clamps to the last non-empty page', () => {
  expect(clampPage(2, 30, 50)).toBe(0) // only one page's worth of data now
  expect(clampPage(5, 120, 50)).toBe(2) // pages 0,1,2 exist (1-50,51-100,101-120)
})

test('exact-boundary total: offset landing exactly on total is out of range', () => {
  // page 1 with pageSize 50 starts at offset 50; total shrinking to exactly
  // 50 means there is no row at offset 50, so page 1 is no longer valid.
  expect(clampPage(1, 50, 50)).toBe(0)
  // but total 51 gives page 1 exactly one row (offset 50), still valid.
  expect(clampPage(1, 51, 50)).toBe(1)
})

test('total 0 clamps to page 0', () => {
  expect(clampPage(0, 0, 50)).toBe(0)
  expect(clampPage(3, 0, 50)).toBe(0)
})

test('clamping is idempotent (re-clamping the clamped result is a no-op, guards against clamp-loop recursion)', () => {
  const first = clampPage(5, 30, 50)
  expect(clampPage(first, 30, 50)).toBe(first)
})

test('windowing honours a non-default page size of 25 (Inbox-tab pageSize setting)', () => {
  // With pageSize 25, a 60-thread view has pages 0 (1-25), 1 (26-50), 2
  // (51-60). Page 2 is valid; page 3 (offset 75) is out of range → clamps to 2.
  expect(clampPage(2, 60, 25)).toBe(2)
  expect(clampPage(3, 60, 25)).toBe(2)
  // Exact boundary: total shrinking to exactly 50 leaves no row at offset 50,
  // so page 2 is out of range and clamps to the last non-empty page (1).
  expect(clampPage(2, 50, 25)).toBe(1)
  expect(clampPage(1, 26, 25)).toBe(1) // page 1 holds one row (offset 25)
})
