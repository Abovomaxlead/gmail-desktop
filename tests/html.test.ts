// Tests: HTML sanitization — strips meta-refresh, base tags, blocks external images.

import { expect, test } from 'vitest'
import { stripActiveMarkup } from '../src/shared/html'

test('removes meta refresh regardless of case and spacing', () => {
  const html = '<p>hi</p><META HTTP-EQUIV="refresh" content="0;url=https://evil.example/">< meta http-equiv=refresh >'
  expect(stripActiveMarkup(html)).toBe('<p>hi</p>')
})

test('removes base tags', () => {
  expect(stripActiveMarkup('<base href="https://evil.example/"><a href="/x">x</a>')).toBe('<a href="/x">x</a>')
})

test('leaves normal content untouched', () => {
  const html = '<div style="color:red"><img src="data:image/png;base64,AA==" alt="metadata"><p>meta base</p></div>'
  expect(stripActiveMarkup(html)).toBe(html)
})

test('keeps an img with a data:image src (signature inline image)', () => {
  const out = stripActiveMarkup('<img src="data:image/png;base64,AAAA" alt="logo" width="120">')
  expect(out).toContain('<img')
  expect(out).toContain('data:image/png;base64,AAAA')
  expect(out).toContain('alt="logo"')
  expect(out).toContain('width="120"')
})

test('keeps an img with an https src', () => {
  const out = stripActiveMarkup('<img src="https://cdn.example/logo.png">')
  expect(out).toContain('https://cdn.example/logo.png')
})

test('strips a data:text/html img src but keeps the element', () => {
  const out = stripActiveMarkup('<img src="data:text/html,<script>alert(1)</script>" alt="x">')
  expect(out).not.toContain('data:text/html')
  expect(out).not.toContain('<script')
  expect(out).toContain('<img')
  expect(out).toContain('alt="x"')
})

test('strips a javascript: img src', () => {
  const out = stripActiveMarkup('<img src="javascript:alert(1)">')
  expect(out).not.toContain('javascript:')
  expect(out).toContain('<img')
})

test('strips an onerror handler from an img', () => {
  const out = stripActiveMarkup('<img src="https://cdn.example/logo.png" onerror="alert(1)">')
  expect(out).not.toContain('onerror')
  expect(out).not.toContain('alert(1)')
  expect(out).toContain('https://cdn.example/logo.png')
})

test('strips inline event handlers on any element', () => {
  const out = stripActiveMarkup('<a href="/x" onclick="steal()">x</a>')
  expect(out).not.toContain('onclick')
  expect(out).not.toContain('steal()')
  expect(out).toContain('href="/x"')
})

test('strips script tags', () => {
  const out = stripActiveMarkup('<p>hi</p><script>alert(1)</script>')
  expect(out).toBe('<p>hi</p>')
})

test('http image src is kept (received-mail images stay behind the allowance gate)', () => {
  const out = stripActiveMarkup('<img src="http://example.com/pixel.png">')
  expect(out).toContain('src="http://example.com/pixel.png"')
})
