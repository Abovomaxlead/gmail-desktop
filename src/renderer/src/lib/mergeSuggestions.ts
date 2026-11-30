/**
 * Recipient-autocomplete merge logic. Combines local mail-history contact
 * suggestions with org-directory lookup results into one ranked, deduped
 * list for the composer's To/Cc/Bcc autocomplete dropdown, enriching local
 * contacts with a directory photo when available.
 */

import type { ContactSuggestion, DirectoryPerson } from '../../../shared/types'

// Merges the two recipient-autocomplete sources for display: local mail
// history first (ranking untouched — someone the user actually mails always
// outranks a directory hit), then directory-only results in API order.
// Dedupe is case-insensitive by email with local winning; directory emails
// are lowercased to match the local store's convention (and to keep the
// dropdown's key={email} unique). Output stays bounded by the inputs
// (8 local + 10 directory), so no extra cap is applied here.
//
// Photos: appended (directory-only) rows carry the directory hit's
// photoUrl straight through. On a dedupe match, the local row (which wins)
// is ENRICHED with the directory hit's photoUrl when the local row has none
// yet — this is the zero-extra-API-calls path: a history contact who's also
// in the org directory gets their photo for free. A local row that already
// has a photoUrl (or whose directory match doesn't have one) is left alone.
export function mergeSuggestions(
  local: ContactSuggestion[],
  directory: DirectoryPerson[],
): ContactSuggestion[] {
  const seen = new Set(local.map((c) => c.email.toLowerCase()))
  // First directory photoUrl per email wins, matching the "duplicate
  // directory entries collapse to the first" rule for appended rows.
  const photoByEmail = new Map<string, string>()
  for (const p of directory) {
    const email = p.email.toLowerCase()
    if (p.photoUrl && !photoByEmail.has(email)) photoByEmail.set(email, p.photoUrl)
  }

  const merged = local.map((c): ContactSuggestion => {
    const enriched = !c.photoUrl && photoByEmail.get(c.email.toLowerCase())
    return enriched ? { ...c, photoUrl: enriched } : c
  })
  for (const p of directory) {
    const email = p.email.toLowerCase()
    if (seen.has(email)) continue
    seen.add(email)
    merged.push({ email, name: p.name, count: 0, lastUsedAt: 0, photoUrl: p.photoUrl })
  }
  return merged
}
