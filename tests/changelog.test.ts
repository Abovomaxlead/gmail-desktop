// Tests: Changelog parser — parses markdown version entries with groups and dates.

import { expect, test } from 'vitest'
import { parseChangelog } from '../src/shared/changelog'

test('empty input returns an empty array', () => {
  expect(parseChangelog('')).toEqual([])
})

test('skips content before the first "## " heading', () => {
  const md = ['# Changelog', '', 'Some preamble text.', '', '## 1.0.0 — 2026-01-01', '', '### Added', '- Thing'].join(
    '\n',
  )
  expect(parseChangelog(md)).toEqual([
    { version: '1.0.0', date: '2026-01-01', groups: [{ title: 'Added', items: ['Thing'] }] },
  ])
})

test('parses two versions with groups, in file order', () => {
  const md = [
    '## 0.2.0 — 2026-07-13',
    '',
    '### Added',
    '- Gmail redesign',
    '- Archive view',
    '',
    '### Fixed',
    '- Draft autosave races',
    '',
    '## 0.1.0 — 2026-07-10',
    '',
    '### Added',
    '- Multi-account OAuth',
  ].join('\n')

  expect(parseChangelog(md)).toEqual([
    {
      version: '0.2.0',
      date: '2026-07-13',
      groups: [
        { title: 'Added', items: ['Gmail redesign', 'Archive view'] },
        { title: 'Fixed', items: ['Draft autosave races'] },
      ],
    },
    {
      version: '0.1.0',
      date: '2026-07-10',
      groups: [{ title: 'Added', items: ['Multi-account OAuth'] }],
    },
  ])
})

test('tolerates a missing date, yielding an empty date string', () => {
  const md = ['## 0.9.0', '', '### Added', '- Something'].join('\n')
  expect(parseChangelog(md)).toEqual([{ version: '0.9.0', date: '', groups: [{ title: 'Added', items: ['Something'] }] }])
})

test('bullets outside a "### " group go into a group titled \'\'', () => {
  const md = ['## 0.5.0 — 2026-02-02', '- Loose bullet before any group', '', '### Added', '- Grouped bullet'].join(
    '\n',
  )
  expect(parseChangelog(md)).toEqual([
    {
      version: '0.5.0',
      date: '2026-02-02',
      groups: [
        { title: '', items: ['Loose bullet before any group'] },
        { title: 'Added', items: ['Grouped bullet'] },
      ],
    },
  ])
})

test('skips malformed/stray lines instead of throwing', () => {
  const md = [
    '## 0.4.0 — 2026-03-03',
    'this is a stray paragraph, not a bullet or heading',
    '### Added',
    '- Real bullet',
    'another stray line',
  ].join('\n')
  expect(parseChangelog(md)).toEqual([
    { version: '0.4.0', date: '2026-03-03', groups: [{ title: 'Added', items: ['Real bullet'] }] },
  ])
})
