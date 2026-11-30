// Tests: Email address list parser — parses RFC 5322 email header format with names and angles.

import { expect, test } from 'vitest'
import { parseAddressList } from '../src/shared/addressList'

const cases: { name: string; input: string; expected: { name: string | null; email: string }[] }[] = [
  { name: 'empty string', input: '', expected: [] },
  { name: 'whitespace only', input: '   ', expected: [] },
  { name: 'bare email', input: 'a@b.com', expected: [{ name: null, email: 'a@b.com' }] },
  {
    name: 'name and angle-bracket email',
    input: 'John Doe <john@doe.com>',
    expected: [{ name: 'John Doe', email: 'john@doe.com' }],
  },
  {
    name: 'quoted name with comma',
    input: '"Doe, John" <j@d.com>',
    expected: [{ name: 'Doe, John', email: 'j@d.com' }],
  },
  {
    name: 'multiple comma-separated entries',
    input: 'Ann <ann@x.com>, bob@x.com, "Carr, Zoe" <zoe@x.com>',
    expected: [
      { name: 'Ann', email: 'ann@x.com' },
      { name: null, email: 'bob@x.com' },
      { name: 'Carr, Zoe', email: 'zoe@x.com' },
    ],
  },
  {
    name: 'angle brackets with empty name',
    input: '<solo@x.com>',
    expected: [{ name: null, email: 'solo@x.com' }],
  },
  {
    name: 'garbage entries are dropped',
    input: 'hello world, not-an-email, , ,',
    expected: [],
  },
  {
    name: 'garbage mixed with valid',
    input: 'garbage, Real Person <real@x.com>',
    expected: [{ name: 'Real Person', email: 'real@x.com' }],
  },
  {
    name: 'trims surrounding whitespace',
    input: '   spaced@x.com   ',
    expected: [{ name: null, email: 'spaced@x.com' }],
  },
  {
    name: 'unquoted name preserved',
    input: 'Marketing Team <team@corp.com>',
    expected: [{ name: 'Marketing Team', email: 'team@corp.com' }],
  },
]

for (const c of cases) {
  test(`parseAddressList: ${c.name}`, () => {
    expect(parseAddressList(c.input)).toEqual(c.expected)
  })
}
