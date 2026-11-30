/**
 * HTML escaping for values the composer injects into the contentEditable body
 * via insertHTML. escapeAttr additionally escapes double quotes so a value is
 * safe inside a double-quoted attribute. Pure.
 */

export function escapeHtml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
}

export function escapeAttr(s: string): string {
  return escapeHtml(s).replace(/"/g, '&quot;')
}
