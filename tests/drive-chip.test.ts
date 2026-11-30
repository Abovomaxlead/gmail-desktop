// Tests: Drive link chip markup — escaping and link hardening.

import { expect, test } from 'vitest'
import { driveChipHtml, stripComposeOnly } from '../src/renderer/src/components/compose/driveChip'
import { t } from '../src/renderer/src/i18n'
import type { DriveFile } from '../src/shared/types'

const file: DriveFile = {
  id: 'f1',
  name: 'Offerte.pdf',
  mimeType: 'application/pdf',
  modifiedTime: '2026-07-20T10:00:00.000Z',
  webViewLink: 'https://drive.google.com/file/d/f1/view',
  iconLink: 'https://drive-thirdparty.googleusercontent.com/16/pdf',
}

test('links to the file and shows its name', () => {
  const html = driveChipHtml(file, t)
  expect(html).toContain('href="https://drive.google.com/file/d/f1/view"')
  expect(html).toContain('Offerte.pdf')
})

test('opens in a new context without leaking the opener', () => {
  const html = driveChipHtml(file, t)
  expect(html).toContain('target="_blank"')
  expect(html).toContain('rel="noopener noreferrer"')
})

test('escapes the file name', () => {
  const html = driveChipHtml({ ...file, name: '<script>alert(1)</script>.pdf' }, t)
  expect(html).not.toContain('<script>')
  expect(html).toContain('&lt;script&gt;')
})

test('escapes quotes in the link so the attribute cannot be broken out of', () => {
  const html = driveChipHtml({ ...file, webViewLink: 'https://x/"onmouseover="alert(1)' }, t)
  expect(html).not.toContain('"onmouseover="')
  expect(html).toContain('&quot;')
})

test('a non-https link is dropped rather than rendered', () => {
  expect(driveChipHtml({ ...file, webViewLink: 'javascript:alert(1)' }, t)).toBe('')
})

// --- card styling (Gmail-like received-mail appearance) -------------------

test('renders the file-type icon at 32px source for crispness', () => {
  const html = driveChipHtml({
    ...file,
    iconLink: 'https://drive-thirdparty.googleusercontent.com/16/type/application/pdf',
  }, t)
  expect(html).toContain('drive-thirdparty.googleusercontent.com/32/type/application/pdf')
  expect(html).toContain('width="18"')
})

test('omits the icon rather than emitting a broken one for an unsafe iconLink', () => {
  const html = driveChipHtml({ ...file, iconLink: 'javascript:alert(1)' }, t)
  expect(html).not.toContain('<img')
  expect(html).not.toContain('javascript:')
  // The name still renders, so the chip degrades to a plain bordered link.
  expect(html).toContain('Offerte.pdf')
})

test('avoids flexbox, which several mail clients do not support', () => {
  const html = driveChipHtml(file, t)
  expect(html).not.toContain('flex')
  expect(html).toContain('display:inline-block')
  expect(html).toContain('vertical-align:middle')
})

test('escapes the name inside the card', () => {
  const html = driveChipHtml({ ...file, name: '<img onerror=x>.pdf' }, t)
  // "onerror" survives as inert text, which is fine — what matters is that the
  // angle brackets are escaped, so it can never become a second element. The
  // only <img> in the output is the icon we built ourselves.
  expect(html).toContain('&lt;img onerror=x&gt;.pdf')
  expect(html.match(/<img/g) ?? []).toHaveLength(1)
  expect(html).toContain('drive-thirdparty')
})

// --- fixed box + remove control -------------------------------------------
// The chip must not be editable: its text is a file name that has to keep
// matching the file it links to. And its remove control is composer furniture
// — it may reach neither the recipient nor the saved draft.

test('the chip is an atomic, uneditable block', () => {
  const html = driveChipHtml(file, t)
  expect(html).toContain('data-drive-chip="1"')
  expect(html).toContain('contenteditable="false"')
})

test('carries a labelled remove control while composing', () => {
  const html = driveChipHtml(file, t)
  expect(html).toContain('data-chip-remove="1"')
  expect(html).toContain('Remove this file')
})

test('the remove control contributes no text to the plain-text part', () => {
  const html = driveChipHtml(file, t)
  // Drawn as an SVG, so innerText sees nothing. A "x" glyph would show up
  // next to every file name in the text/plain alternative.
  expect(html).toContain('<svg')
  expect(html).not.toContain('×')
})

test('stripping leaves the link, the name and the icon untouched', () => {
  const out = stripComposeOnly(driveChipHtml(file, t))
  expect(out).toContain('href="https://drive.google.com/file/d/f1/view"')
  expect(out).toContain('Offerte.pdf')
  expect(out).toContain('<img')
})

test('stripping removes the whole control, leaving no dangling tag', () => {
  const out = stripComposeOnly(driveChipHtml(file, t))
  expect(out).not.toContain('data-chip-remove')
  expect(out).not.toContain('data-compose-only')
  expect(out).not.toContain('<svg')
  // Balanced: the control nests elements, so a non-greedy match would cut it
  // in half and leave its closing tag behind.
  expect((out.match(/<span\b/g) ?? []).length).toBe((out.match(/<\/span>/g) ?? []).length)
})

test('strips every chip in a body, not just the first', () => {
  const body = `<p>Zie ${driveChipHtml(file, t)} en ${driveChipHtml({ ...file, id: 'f2', name: 'Tweede.pdf' }, t)}</p>`
  const out = stripComposeOnly(body)
  expect(out).not.toContain('data-chip-remove')
  expect(out).toContain('Offerte.pdf')
  expect(out).toContain('Tweede.pdf')
})

test('leaves a body without chips exactly as it was', () => {
  const body = '<p>Hoi <b>Luca</b>, zie <span style="color:red">dit</span>.</p>'
  expect(stripComposeOnly(body)).toBe(body)
})

test('a nested span inside the control does not cut the scan short', () => {
  // Not markup the chip builds today, but the scanner counts depth precisely
  // so that stays true if the control ever gains a nested element. Taking the
  // first </span> would strip the inner one and leave the outer dangling.
  const body = '<p>a<span data-compose-only="1"><span>x</span></span>b</p>'
  expect(stripComposeOnly(body)).toBe('<p>ab</p>')
})
