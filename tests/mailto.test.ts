// Tests: Mailto URL parser — parses RFC 6068 mailto links with address, subject, body, cc.

import { expect, test } from 'vitest'
import { parseMailto } from '../src/shared/mailto'

// Table-driven per RFC 6068 basics: address, ?subject=/&body=/&cc=,
// percent-decoding, '+' is NOT space (that's application/x-www-form-urlencoded,
// not this scheme), multiple comma-separated addresses join into `to`.
const cases: Array<[string, string, ReturnType<typeof parseMailto>]> = [
  ['plain address, no query', 'mailto:bob@example.com', { to: 'bob@example.com' }],
  [
    'full params: subject, body, cc',
    'mailto:bob@example.com?subject=Hi&body=Hello&cc=carol@example.com',
    { to: 'bob@example.com', subject: 'Hi', body: 'Hello', cc: 'carol@example.com' },
  ],
  [
    'percent-encoded chars decode, "+" stays literal (not a space)',
    'mailto:bob@example.com?subject=Hi%20There&body=Line1%0ALine2+more',
    { to: 'bob@example.com', subject: 'Hi There', body: 'Line1\nLine2+more' },
  ],
  [
    'empty address with params still parses the query',
    'mailto:?subject=Hello&body=Hi',
    { to: '', subject: 'Hello', body: 'Hi' },
  ],
  [
    'multiple addresses comma-joined into `to`',
    'mailto:bob@example.com,carol@example.com?subject=Team',
    { to: 'bob@example.com, carol@example.com', subject: 'Team' },
  ],
  ['invalid: not a mailto url', 'https://example.com', null],
  ['invalid: empty string', '', null],
]

test.each(cases)('%s', (_name, url, expected) => {
  expect(parseMailto(url)).toEqual(expected)
})
