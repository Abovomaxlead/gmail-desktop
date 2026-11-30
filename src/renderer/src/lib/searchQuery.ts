/**
 * Turns the search UI into query strings and back. `toggleToken`/`hasToken`
 * back the quick-filter chips in the search dropdown (clicking a chip adds or
 * removes one operator), while `buildQuery`/`fieldsFromQuery` are the two
 * directions of the advanced search-options panel: the panel opens pre-filled
 * from whatever is in the search box, and closes by writing a Gmail-style
 * query back into it. Keeping this here means both live off one syntax rather
 * than each hand-rolling operator strings.
 */

import { tokenize } from '../../../shared/search'

/** Relative-age presets offered by the "Date within" select. */
export const DATE_WITHIN = ['1d', '3d', '7d', '1m', '6m', '1y'] as const
export type DateWithin = (typeof DATE_WITHIN)[number]

/** `in:` scopes offered by the "Search in" select. */
export const SEARCH_SCOPES = ['inbox', 'anywhere', 'spam', 'trash'] as const
export type SearchScope = (typeof SEARCH_SCOPES)[number]

export interface SearchFields {
  from: string
  to: string
  subject: string
  /** Free-text terms that must be present. */
  hasWords: string
  /** Free-text terms that must be absent (written back as `-term`). */
  notWords: string
  hasAttachment: boolean
  unread: boolean
  starred: boolean
  within: DateWithin | ''
  scope: SearchScope | ''
}

export const EMPTY_FIELDS: SearchFields = {
  from: '',
  to: '',
  subject: '',
  hasWords: '',
  notWords: '',
  hasAttachment: false,
  unread: false,
  starred: false,
  within: '',
  scope: '',
}

export function isEmptyFields(f: SearchFields): boolean {
  return buildQuery(f) === ''
}

// Only quote when a value would otherwise tokenize into several terms.
function quote(v: string): string {
  return /\s/.test(v) ? `"${v.replace(/"/g, '')}"` : v
}

function op(name: string, value: string): string[] {
  const v = value.trim()
  return v ? [`${name}:${quote(v)}`] : []
}

export function buildQuery(f: SearchFields): string {
  return [
    ...op('from', f.from),
    ...op('to', f.to),
    ...op('subject', f.subject),
    ...(f.hasAttachment ? ['has:attachment'] : []),
    ...(f.unread ? ['is:unread'] : []),
    ...(f.starred ? ['is:starred'] : []),
    ...(f.within ? [`newer_than:${f.within}`] : []),
    ...(f.scope ? [`in:${f.scope}`] : []),
    ...tokenize(f.hasWords.trim()),
    ...tokenize(f.notWords.trim()).map((t) => (t.startsWith('-') ? t : `-${t}`)),
  ].join(' ')
}

function unquote(v: string): string {
  return v.startsWith('"') && v.endsWith('"') ? v.slice(1, -1) : v
}

/**
 * Best-effort inverse of `buildQuery`. Operators the panel has a field for land
 * in that field; everything else (including operators only Gmail understands)
 * is preserved as free text so opening and closing the panel never silently
 * drops part of the user's query.
 */
export function fieldsFromQuery(query: string): SearchFields {
  const f: SearchFields = { ...EMPTY_FIELDS }
  const words: string[] = []
  const notWords: string[] = []

  for (const raw of tokenize(query.trim())) {
    const negated = raw.startsWith('-') && raw.length > 1
    const tok = negated ? raw.slice(1) : raw
    const i = tok.indexOf(':')
    const name = i > 0 ? tok.slice(0, i).toLowerCase() : ''
    const value = i > 0 ? unquote(tok.slice(i + 1)) : ''

    if (negated) {
      notWords.push(unquote(tok))
      continue
    }
    if (name === 'from' && !f.from) f.from = value
    else if (name === 'to' && !f.to) f.to = value
    else if (name === 'subject' && !f.subject) f.subject = value
    else if (name === 'has' && value.toLowerCase() === 'attachment') f.hasAttachment = true
    else if (name === 'is' && value.toLowerCase() === 'unread') f.unread = true
    else if (name === 'is' && value.toLowerCase() === 'starred') f.starred = true
    else if (name === 'newer_than' && (DATE_WITHIN as readonly string[]).includes(value.toLowerCase()))
      f.within = value.toLowerCase() as DateWithin
    else if (name === 'in' && (SEARCH_SCOPES as readonly string[]).includes(value.toLowerCase()))
      f.scope = value.toLowerCase() as SearchScope
    else words.push(raw)
  }

  f.hasWords = words.join(' ')
  f.notWords = notWords.join(' ')
  return f
}

export function hasToken(query: string, token: string): boolean {
  const wanted = token.toLowerCase()
  return tokenize(query.trim()).some((t) => t.toLowerCase() === wanted)
}

/** Adds `token` to the query, or removes it when it is already there. */
export function toggleToken(query: string, token: string): string {
  const wanted = token.toLowerCase()
  const kept = tokenize(query.trim()).filter((t) => t.toLowerCase() !== wanted)
  if (hasToken(query, token)) return kept.join(' ')
  return [...kept, token].join(' ')
}
