/**
 * Caret bookkeeping for the compose body. Every "insert something" control in
 * the toolbar (link, photo, Drive file, proposed time slots) opens a popover
 * whose own field or checkbox steals focus, which collapses the body's
 * selection — so by the time the user confirms, execCommand would insert
 * wherever Chromium last left the caret, typically the top of the body.
 *
 * This hook owns that one caret: captureRange() stashes the in-body selection
 * at the moment a popover opens, insertHtml() restores it before inserting so
 * the markup lands where the user was typing, and replaceAllHtml() swaps the
 * whole body through the same execCommand path — which, unlike assigning
 * innerHTML, joins the contentEditable undo stack so Ctrl+Z can undo it.
 *
 * One shared range is correct here: each popover renders a full-screen
 * click-catcher that closes it, so only one can ever be open at a time.
 */

import { useRef, type RefObject } from 'react'

export interface ComposeBody {
  /**
   * Stash the current selection if it lives inside the body, and return it so
   * callers can pre-fill from the selected text (Gmail-style link text).
   */
  captureRange(): Range | null
  /** Focus the body and re-select the stashed range, then forget it. */
  restoreRange(): void
  /** Insert `html` at the stashed caret, joining the undo stack. */
  insertHtml(html: string): void
  /** Replace the entire body with `html`, joining the undo stack. */
  replaceAllHtml(html: string): void
}

export function useComposeBody(bodyRef: RefObject<HTMLDivElement | null>): ComposeBody {
  const savedRange = useRef<Range | null>(null)

  const captureRange = (): Range | null => {
    const sel = window.getSelection()
    const range =
      sel && sel.rangeCount > 0 && bodyRef.current?.contains(sel.anchorNode)
        ? sel.getRangeAt(0).cloneRange()
        : null
    savedRange.current = range
    return range
  }

  const restoreRange = (): void => {
    bodyRef.current?.focus()
    const sel = window.getSelection()
    if (sel && savedRange.current) {
      sel.removeAllRanges()
      sel.addRange(savedRange.current)
    }
    savedRange.current = null
  }

  // document.execCommand is deprecated but still the pragmatic choice for a v1
  // contentEditable toolbar, and it is the only insert path that records an
  // undo entry — no external editor dependency.
  const insertHtml = (html: string): void => {
    restoreRange()
    document.execCommand('insertHTML', false, html)
  }

  const replaceAllHtml = (html: string): void => {
    const body = bodyRef.current
    if (!body) return
    body.focus()
    const range = document.createRange()
    range.selectNodeContents(body)
    const sel = window.getSelection()
    sel?.removeAllRanges()
    sel?.addRange(range)
    savedRange.current = null
    document.execCommand('insertHTML', false, html)
  }

  return { captureRange, restoreRange, insertHtml, replaceAllHtml }
}
