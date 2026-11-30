// Tests: Signature URL validation — scheme and domain security checks.

import { expect, test } from 'vitest'
import { validateSignatureUrl } from '../src/renderer/src/lib/signatureLink'

const cases: { input: string; expected: string | null }[] = [
  // Well-formed http/https pass through (WHATWG normalization adds the slash).
  { input: 'https://example.com', expected: 'https://example.com/' },
  { input: 'http://example.com/path?q=1', expected: 'http://example.com/path?q=1' },
  { input: 'HTTPS://Example.com', expected: 'https://example.com/' },
  // A bare host is assumed https.
  { input: 'example.com', expected: 'https://example.com/' },
  { input: 'sub.example.com/foo', expected: 'https://sub.example.com/foo' },
  // Surrounding whitespace is trimmed.
  { input: '  https://example.com/  ', expected: 'https://example.com/' },
  // Non-http(s) schemes are rejected, including active/dangerous ones.
  { input: 'javascript:alert(1)', expected: null },
  { input: 'mailto:foo@bar.com', expected: null },
  { input: 'ftp://files.example.com', expected: null },
  { input: 'data:text/html,<b>x</b>', expected: null },
  // Empty / whitespace-only is rejected.
  { input: '', expected: null },
  { input: '   ', expected: null },
]

test.each(cases)('validateSignatureUrl(%j) -> %j', ({ input, expected }) => {
  expect(validateSignatureUrl(input)).toBe(expected)
})
