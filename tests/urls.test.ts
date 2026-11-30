// Tests: web-address normalisation and scheme guarding for user-entered URLs.

import { expect, test } from 'vitest'
import { normalizeWebUrl } from '../src/shared/urls'

test('prepends https to a bare host', () => {
  expect(normalizeWebUrl('example.com/a')).toBe('https://example.com/a')
})

test('keeps an existing http or https scheme', () => {
  expect(normalizeWebUrl('http://example.com')).toBe('http://example.com')
  expect(normalizeWebUrl('https://example.com')).toBe('https://example.com')
})

test('trims surrounding whitespace', () => {
  expect(normalizeWebUrl('  example.com  ')).toBe('https://example.com')
})

test('rejects empty input', () => {
  expect(normalizeWebUrl('')).toBeNull()
  expect(normalizeWebUrl('   ')).toBeNull()
})

test('rejects dangerous schemes regardless of case', () => {
  for (const raw of [
    'javascript:alert(1)',
    'JavaScript:alert(1)',
    '  JaVaScRiPt:alert(1)',
    'data:text/html,<script>',
    'data:image/png;base64,AAAA',
    'file:///etc/passwd',
    'vbscript:msgbox',
  ]) {
    expect(normalizeWebUrl(raw)).toBeNull()
  }
})

test('rejects schemes obfuscated with C0 control characters', () => {
  expect(normalizeWebUrl('java\tscript:alert(1)')).toBeNull()
  expect(normalizeWebUrl('java\nscript:alert(1)')).toBeNull()
  expect(normalizeWebUrl('\x01javascript:alert(1)')).toBeNull()
})

test('mailto is not a web address', () => {
  expect(normalizeWebUrl('mailto:a@b.com')).toBeNull()
})

test('treats a colon followed by digits as a port, not a scheme', () => {
  expect(normalizeWebUrl('localhost:3000')).toBe('https://localhost:3000')
  expect(normalizeWebUrl('internal-tool:9000')).toBe('https://internal-tool:9000')
  expect(normalizeWebUrl('example.com:8080/path')).toBe('https://example.com:8080/path')
  expect(normalizeWebUrl('host:8080?q=1')).toBe('https://host:8080?q=1')
  expect(normalizeWebUrl('host:8080#frag')).toBe('https://host:8080#frag')
})

test('a dangerous scheme is still rejected even though it has a colon', () => {
  expect(normalizeWebUrl('javascript:alert(1)')).toBeNull()
  expect(normalizeWebUrl('data:text/html,<script>')).toBeNull()
  expect(normalizeWebUrl('mailto:a@b.com')).toBeNull()
})
