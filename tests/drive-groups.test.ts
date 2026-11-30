// Tests: Drive picker grid helpers — date bucketing, folder detection, icon sizing.

import { expect, test } from 'vitest'
import {
  driveIconUrl,
  FOLDER_MIME,
  groupByModified,
  isFolder,
} from '../src/renderer/src/components/compose/driveGroups'
import type { DriveFile } from '../src/shared/types'

// Fixed local instant: Wed 29 Jul 2026, 14:00 local.
const NOW = new Date(2026, 6, 29, 14, 0, 0).getTime()

function file(name: string, modified: Date | string, mimeType = 'application/pdf'): DriveFile {
  return {
    id: name,
    name,
    mimeType,
    modifiedTime: typeof modified === 'string' ? modified : modified.toISOString(),
    webViewLink: `https://drive.google.com/file/d/${name}/view`,
    iconLink: 'https://drive-thirdparty.googleusercontent.com/16/type/application/pdf',
  }
}

test('buckets by local calendar day, not elapsed hours', () => {
  // 23:50 yesterday is "yesterday" even when only a few hours have passed.
  const nearMidnight = new Date(2026, 6, 29, 0, 10, 0).getTime()
  const groups = groupByModified([file('a', new Date(2026, 6, 28, 23, 50, 0))], nearMidnight)
  expect(groups.map((g) => g.key)).toEqual(['yesterday'])
})

test('splits today, yesterday, earlier this month and earlier', () => {
  const groups = groupByModified(
    [
      file('today', new Date(2026, 6, 29, 9, 0, 0)),
      file('yesterday', new Date(2026, 6, 28, 9, 0, 0)),
      file('thisMonth', new Date(2026, 6, 3, 9, 0, 0)),
      file('lastYear', new Date(2025, 1, 3, 9, 0, 0)),
    ],
    NOW,
  )
  expect(groups.map((g) => g.key)).toEqual(['today', 'yesterday', 'thisMonth', 'earlier'])
  expect(groups.map((g) => g.files[0].name)).toEqual(['today', 'yesterday', 'thisMonth', 'lastYear'])
})

test('omits empty buckets entirely', () => {
  const groups = groupByModified([file('a', new Date(2026, 6, 29, 9, 0, 0))], NOW)
  expect(groups).toHaveLength(1)
  expect(groups[0].key).toBe('today')
})

test('preserves the order Drive returned within a group', () => {
  const groups = groupByModified(
    [
      file('first', new Date(2026, 6, 29, 9, 0, 0)),
      file('second', new Date(2026, 6, 29, 8, 0, 0)),
      file('third', new Date(2026, 6, 29, 12, 0, 0)),
    ],
    NOW,
  )
  expect(groups[0].files.map((f) => f.name)).toEqual(['first', 'second', 'third'])
})

test('an unparseable timestamp still shows up rather than vanishing', () => {
  const groups = groupByModified([file('broken', 'not-a-date')], NOW)
  expect(groups).toHaveLength(1)
  expect(groups[0].key).toBe('earlier')
  expect(groups[0].files[0].name).toBe('broken')
})

test('an empty list yields no groups', () => {
  expect(groupByModified([], NOW)).toEqual([])
})

test('recognises folders so they can be navigated instead of inserted', () => {
  expect(isFolder(file('docs', new Date(NOW), FOLDER_MIME))).toBe(true)
  expect(isFolder(file('a.pdf', new Date(NOW)))).toBe(false)
})

test('scales the icon URL to the requested size', () => {
  const link = 'https://drive-thirdparty.googleusercontent.com/16/type/application/pdf'
  expect(driveIconUrl(link, 64)).toContain('/64/type/application/pdf')
  expect(driveIconUrl(link, 32)).toContain('/32/type/application/pdf')
  expect(driveIconUrl(link, 16)).toBe(link)
})

test('refuses a non-http icon link so it can never reach an img src', () => {
  expect(driveIconUrl('javascript:alert(1)', 64)).toBeNull()
  expect(driveIconUrl('', 64)).toBeNull()
  expect(driveIconUrl('data:image/png;base64,AAA', 64)).toBeNull()
})
