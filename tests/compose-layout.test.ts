// Tests: layout template application — body replaced, signature preserved.

import { expect, test } from 'vitest'
import {
  applyTemplate,
  builtinTemplates,
  hasContentBeyondSignature,
  previewHtml,
  stripSignatureBlock,
} from '../src/renderer/src/components/compose/templates'

// Identity translator: returns the key, so assertions can check that every
// text slot actually went through t() instead of being hardcoded.
const idT = (key: string): string => key

const SIG = '<div data-signature="1">Groet,<br>Luca</div>'

test('replaces the body and re-appends the marked signature', () => {
  const out = applyTemplate(`<p>oude tekst</p>${SIG}`, '<h1>Nieuw</h1>')
  expect(out).toContain('<h1>Nieuw</h1>')
  expect(out).not.toContain('oude tekst')
  expect(out).toContain('data-signature="1"')
  expect(out).toContain('Luca')
})

test('the signature ends up after the template', () => {
  const out = applyTemplate(`<p>oud</p>${SIG}`, '<h1>Nieuw</h1>')
  expect(out.indexOf('<h1>Nieuw</h1>')).toBeLessThan(out.indexOf('data-signature'))
})

test('replaces without re-appending when no marker is present', () => {
  const out = applyTemplate('<p>oud</p><div>Groet, Luca</div>', '<h1>Nieuw</h1>')
  expect(out).toBe('<h1>Nieuw</h1>')
})

test('handles an empty body', () => {
  expect(applyTemplate('', '<h1>Nieuw</h1>')).toBe('<h1>Nieuw</h1>')
})

test('every builtin template has an id, a name and non-empty html', () => {
  const templates = builtinTemplates(idT)
  expect(templates).toHaveLength(5)
  for (const tpl of templates) {
    expect(tpl.id).toBeTruthy()
    expect(tpl.name).toBeTruthy()
    expect(tpl.html.length).toBeGreaterThan(0)
  }
})

test('builtin templates reference no external resources', () => {
  for (const tpl of builtinTemplates(idT)) {
    expect(tpl.html).not.toMatch(/<img|<script|<link|@import|url\(/i)
  }
})

test('builtin template ids are unique', () => {
  const ids = builtinTemplates(idT).map((tpl) => tpl.id)
  expect(new Set(ids).size).toBe(ids.length)
})

test('every visible string in a builtin template comes from t()', () => {
  // With the identity translator every localized slot renders as its own key,
  // so any run of letters that is NOT a layout.* key is hardcoded copy.
  for (const tpl of builtinTemplates(idT)) {
    const textOnly = tpl.html.replace(/<[^>]*>/g, ' ')
    for (const word of textOnly.split(/\s+/).filter(Boolean)) {
      expect(word.startsWith('layout.')).toBe(true)
    }
  }
})

test('the picker name is localized too', () => {
  expect(builtinTemplates(idT).map((tpl) => tpl.name)).toEqual([
    'layout.business',
    'layout.announcement',
    'layout.newsletter',
    'layout.invitation',
    'layout.thanks',
  ])
})

const NESTED_SIG =
  '<div data-signature="1"><div>Luca Manuel</div><div>Sales Lead</div>' +
  '<div><a href="mailto:x@example.com">x@example.com</a></div></div>'

test('preserves a nested-div signature in full', () => {
  const out = applyTemplate(`<p>oud</p>${NESTED_SIG}`, '<h1>Nieuw</h1>')
  expect(out).toBe(`<h1>Nieuw</h1>${NESTED_SIG}`)
  expect(out).toContain('Sales Lead')
  expect(out).toContain('x@example.com')
})

test('the carried-over signature has balanced div tags', () => {
  const out = applyTemplate(`<p>oud</p>${NESTED_SIG}`, '<h1>Nieuw</h1>')
  const opens = (out.match(/<div\b/gi) ?? []).length
  const closes = (out.match(/<\/div>/gi) ?? []).length
  expect(opens).toBe(closes)
})

test('content after the signature is not carried over', () => {
  const out = applyTemplate(`<p>oud</p>${NESTED_SIG}<p>na</p>`, '<h1>Nieuw</h1>')
  expect(out).toBe(`<h1>Nieuw</h1>${NESTED_SIG}`)
  expect(out).not.toContain('na</p>')
})

test('an unbalanced signature block is kept rather than dropped', () => {
  const out = applyTemplate('<p>oud</p><div data-signature="1"><div>A</div>', '<h1>Nieuw</h1>')
  expect(out).toContain('data-signature="1"')
  expect(out).toContain('A')
})

// --- stripSignatureBlock: what "save current message as template" stores ---

test('stripping removes a simple signature block', () => {
  expect(stripSignatureBlock(`<p>Beste</p>${SIG}`)).toBe('<p>Beste</p>')
})

test('stripping removes a nested-div signature in full', () => {
  expect(stripSignatureBlock(`<p>Beste</p>${NESTED_SIG}`)).toBe('<p>Beste</p>')
})

test('stripping keeps content that follows the signature', () => {
  expect(stripSignatureBlock(`<p>a</p>${NESTED_SIG}<p>b</p>`)).toBe('<p>a</p><p>b</p>')
})

test('stripping leaves html without a marker untouched', () => {
  expect(stripSignatureBlock('<p>a</p><div>Groet, Luca</div>')).toBe('<p>a</p><div>Groet, Luca</div>')
})

test('stripping an unbalanced signature block drops it to the end', () => {
  expect(stripSignatureBlock('<p>a</p><div data-signature="1"><div>A</div>')).toBe('<p>a</p>')
})

test('a template saved from a signed body applies without duplicating the signature', () => {
  // The feature's natural first use: write a boilerplate mail that already
  // carries the signature, save it, reuse it. Saving verbatim baked the
  // signature into the template, so applying it appended the live signature
  // after one the template already contained.
  const saved = stripSignatureBlock(`<p>Boilerplate</p>${NESTED_SIG}`)
  const out = applyTemplate(`<p>iets anders</p>${NESTED_SIG}`, saved)
  expect(out.match(/data-signature/g) ?? []).toHaveLength(1)
  expect(out).toBe(`<p>Boilerplate</p>${NESTED_SIG}`)
})

test('a template saved from a nested-div signed body does not poison later applies', () => {
  // extractSignatureBlock matches the FIRST data-signature occurrence. With
  // the signature baked into the template that is the template's own copy,
  // so the live signature stops being the one that is carried over.
  const saved = stripSignatureBlock(`<p>Boilerplate</p>${NESTED_SIG}`)
  const live = '<div data-signature="1"><div>Nieuwe Naam</div></div>'
  const out = applyTemplate(`<p>oud</p>${live}`, saved)
  expect(out).toContain('Nieuwe Naam')
  expect(out).not.toContain('Sales Lead')
})

// --- hasContentBeyondSignature: does applying a layout destroy anything? ---

test('an empty body has nothing beyond the signature', () => {
  expect(hasContentBeyondSignature('')).toBe(false)
  expect(hasContentBeyondSignature('<div><br></div>')).toBe(false)
  expect(hasContentBeyondSignature('<p>&nbsp;</p>\n  ')).toBe(false)
})

test('a body holding only a signature has nothing beyond it', () => {
  expect(hasContentBeyondSignature(`<br>${NESTED_SIG}`)).toBe(false)
})

test('typed text beyond the signature counts as content', () => {
  expect(hasContentBeyondSignature(`<p>Hoi Ann</p>${SIG}`)).toBe(true)
})

test('a quoted reply thread counts as content', () => {
  expect(hasContentBeyondSignature('<br><blockquote>Op maandag schreef Ann:</blockquote>')).toBe(true)
})

test('an inserted Drive chip or slot list counts as content even with no stray text', () => {
  expect(hasContentBeyondSignature('<a href="https://drive.google.com/x"><img src="i.png"></a>')).toBe(true)
  expect(hasContentBeyondSignature('<ul><li><a href="https://cal">x</a></li></ul>')).toBe(true)
})

// --- preview sanitization -------------------------------------------------
// A saved template is whatever was in the user's compose body, and the layout
// picker renders it via dangerouslySetInnerHTML into app chrome rather than a
// sandboxed iframe.

test('preview strips script tags', () => {
  const out = previewHtml('<div>ok<script>alert(1)</script></div>')
  expect(out).not.toContain('<script')
  expect(out).not.toContain('alert(1)')
  expect(out).toContain('ok')
})

test('preview strips inline event handlers', () => {
  const out = previewHtml('<div onclick="alert(1)" onerror="x()">ok</div>')
  expect(out).not.toMatch(/onclick/i)
  expect(out).not.toMatch(/onerror/i)
  expect(out).toContain('ok')
})

test('preview strips every href so a javascript: link cannot activate', () => {
  const out = previewHtml('<a href="javascript:alert(1)">x</a><a href="https://ok.nl">y</a>')
  expect(out).not.toContain('javascript:')
  expect(out).not.toMatch(/href=/i)
  // The anchors themselves stay, so the preview still looks like the template.
  expect(out).toContain('x')
  expect(out).toContain('y')
})

test('preview drops an unsafe img src but keeps a real one', () => {
  expect(previewHtml('<img src="vbscript:x">')).not.toContain('vbscript')
  expect(previewHtml('<img src="https://x/y.png">')).toContain('https://x/y.png')
})

test('preview leaves ordinary layout markup intact', () => {
  const html = '<div style="color:#202124"><h1>Aankondiging</h1><p>tekst</p></div>'
  expect(previewHtml(html)).toBe(html)
})
