// Tests: Mailto URL parsing — compose seed generation from mailto links.

import { expect, test } from 'vitest'
import { findMailtoArg, mailtoToComposeSeed } from '../src/main/shell-mailto'

test('mailtoToComposeSeed builds a ComposeSeed with the body escaped to HTML', () => {
  expect(mailtoToComposeSeed('mailto:bob@example.com?subject=Hi&body=a%20%3C%3E%26%20b%0Aline2')).toEqual({
    to: 'bob@example.com',
    subject: 'Hi',
    html: 'a &lt;&gt;&amp; b<br>line2',
  })
})

test('mailtoToComposeSeed omits fields absent from the mailto url', () => {
  expect(mailtoToComposeSeed('mailto:bob@example.com')).toEqual({ to: 'bob@example.com' })
})

test('mailtoToComposeSeed returns null for a non-mailto url', () => {
  expect(mailtoToComposeSeed('https://example.com')).toBeNull()
})

test('findMailtoArg picks the mailto: entry out of an argv list', () => {
  expect(findMailtoArg(['/usr/bin/gmail', '--flag', 'mailto:bob@example.com'])).toBe('mailto:bob@example.com')
  expect(findMailtoArg(['/usr/bin/gmail', '--flag'])).toBeUndefined()
})
