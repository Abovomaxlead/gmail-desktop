/**
 * Tests for splitting a message body into the sender's text and the quoted
 * history below it (shared/quotedText.ts) — the data behind the reader's "···"
 * collapse toggle.
 */
import { describe, expect, it } from 'vitest'
import { splitQuotedHtml, splitQuotedText } from '../src/shared/quotedText'

describe('splitQuotedHtml', () => {
  it('splits a Gmail reply at the gmail_quote block', () => {
    const html = '<div>Sounds good.</div><div class="gmail_quote"><blockquote>old mail</blockquote></div>'
    const { visible, quoted } = splitQuotedHtml(html)
    expect(visible).toBe('<div>Sounds good.</div>')
    expect(quoted).toContain('old mail')
  })

  it('splits at a cited blockquote', () => {
    const html = '<p>Agreed.</p><blockquote type="cite"><p>The original question</p></blockquote>'
    expect(splitQuotedHtml(html).visible).toBe('<p>Agreed.</p>')
  })

  it('leaves an ordinary blockquote alone', () => {
    // A pull-quote in a newsletter is formatting, not a reply history.
    const html = '<p>Read this:</p><blockquote><p>a pull quote</p></blockquote><p>Thoughts?</p>'
    expect(splitQuotedHtml(html)).toEqual({ visible: html, quoted: '' })
  })

  it('splits an Outlook reply at its reply-header div', () => {
    const html = '<p>Thanks.</p><div id="divRplyFwdMsg"><b>From:</b> Ada</div><p>quoted</p>'
    expect(splitQuotedHtml(html).visible).toBe('<p>Thanks.</p>')
  })

  it('splits at an Original Message banner', () => {
    const html = '<p>OK.</p>-----Original Message-----<br>From: Ada'
    expect(splitQuotedHtml(html).visible).toBe('<p>OK.</p>')
  })

  it('cuts at the outermost quote when replies are nested', () => {
    const html =
      '<p>Latest.</p><div class="gmail_quote"><p>mid</p><div id="divRplyFwdMsg">oldest</div></div>'
    expect(splitQuotedHtml(html).visible).toBe('<p>Latest.</p>')
  })

  it('does not collapse a body that is nothing but a quote', () => {
    const html = '<div class="gmail_quote"><blockquote>only the quote</blockquote></div>'
    expect(splitQuotedHtml(html)).toEqual({ visible: html, quoted: '' })
  })

  it('does not collapse when only markup precedes the quote', () => {
    const html = '<div><br></div><div class="gmail_quote">the quote</div>'
    expect(splitQuotedHtml(html)).toEqual({ visible: html, quoted: '' })
  })

  it('does not collapse an empty quote block', () => {
    const html = '<p>Body.</p><div class="gmail_quote">   </div>'
    expect(splitQuotedHtml(html)).toEqual({ visible: html, quoted: '' })
  })

  it('leaves a message with no quote untouched', () => {
    const html = '<p>Just a note.</p>'
    expect(splitQuotedHtml(html)).toEqual({ visible: html, quoted: '' })
  })

  it('ignores entity-only content when deciding there is something to show', () => {
    const html = '&nbsp;&nbsp;<div class="gmail_quote">the quote</div>'
    expect(splitQuotedHtml(html)).toEqual({ visible: html, quoted: '' })
  })
})

describe('splitQuotedText', () => {
  it('splits at the first > line', () => {
    const text = 'Yes, that works.\n\n> the original\n> second line'
    const { visible, quoted } = splitQuotedText(text)
    expect(visible).toBe('Yes, that works.')
    expect(quoted).toBe('> the original\n> second line')
  })

  it('splits at an attribution line', () => {
    const text = 'Done.\n\nOn Tue, 1 Jul 2026, Ada wrote:\nthe original'
    expect(splitQuotedText(text).visible).toBe('Done.')
  })

  it('splits at a long underscore separator', () => {
    const text = 'See below.\n____________________\nFrom: Ada'
    expect(splitQuotedText(text).visible).toBe('See below.')
  })

  it('does not collapse a body that opens with the quote', () => {
    const text = '> only quoted text'
    expect(splitQuotedText(text)).toEqual({ visible: text, quoted: '' })
  })

  it('does not collapse when nothing but blank lines precede the quote', () => {
    const text = '\n\n> quoted'
    expect(splitQuotedText(text)).toEqual({ visible: text, quoted: '' })
  })

  it('leaves an unquoted body untouched', () => {
    const text = 'A short note.\nWith two lines.'
    expect(splitQuotedText(text)).toEqual({ visible: text, quoted: '' })
  })
})
