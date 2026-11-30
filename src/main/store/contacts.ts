/**
 * Derives contact/address-autocomplete suggestions from locally synced mail
 * headers (no separate contacts table). Aggregates unique From/To/Cc
 * addresses per account, then filters and ranks them for a compose query
 * (same-domain boost, frequency, recency, then alphabetical) via
 * suggestContacts / aggregateContacts / rankSuggestions.
 */

import type { DB } from './db'
import type { ContactSuggestion } from '../../shared/types'
import { parseAddressList } from '../../shared/addressList'

// Public webmail providers where "same domain as my account" carries no
// organizational signal — a gmail.com account shouldn't boost every other
// gmail.com address to the top.
const PUBLIC_PROVIDERS = new Set([
  'gmail.com',
  'googlemail.com',
  'outlook.com',
  'hotmail.com',
  'live.com',
  'yahoo.com',
])

function domainOf(email: string): string {
  const at = email.lastIndexOf('@')
  return at === -1 ? '' : email.slice(at + 1).toLowerCase()
}

export function accountEmailById(db: DB, accountId: number): string {
  const r = db.prepare(`SELECT email FROM accounts WHERE id = ?`).get(accountId) as { email: string } | undefined
  return (r?.email ?? '').toLowerCase()
}

// Full aggregate over the account's synced mail headers → one entry per unique
// (lowercased) email, excluding the account's own address. This is the
// expensive DB scan; the IPC layer caches its result so keystrokes only
// re-rank, never re-scan.
export function aggregateContacts(db: DB, accountId: number, accountEmail: string): ContactSuggestion[] {
  const rows = db
    .prepare(`SELECT from_addr, to_addrs, cc_addrs, date FROM messages WHERE account_id = ?`)
    .all(accountId) as { from_addr: string; to_addrs: string; cc_addrs: string; date: number }[]

  const own = accountEmail.toLowerCase()
  interface Acc {
    email: string
    count: number
    lastUsedAt: number
    names: Map<string, number>
  }
  const byEmail = new Map<string, Acc>()

  for (const row of rows) {
    for (const header of [row.from_addr, row.to_addrs, row.cc_addrs]) {
      for (const parsed of parseAddressList(header)) {
        const email = parsed.email.toLowerCase()
        if (email === own) continue
        let acc = byEmail.get(email)
        if (!acc) {
          acc = { email, count: 0, lastUsedAt: 0, names: new Map() }
          byEmail.set(email, acc)
        }
        acc.count += 1
        if (row.date > acc.lastUsedAt) acc.lastUsedAt = row.date
        if (parsed.name) acc.names.set(parsed.name, (acc.names.get(parsed.name) ?? 0) + 1)
      }
    }
  }

  return [...byEmail.values()].map((acc) => {
    let bestName: string | null = null
    let bestCount = 0
    for (const [name, n] of acc.names) {
      if (n > bestCount) {
        bestCount = n
        bestName = name
      }
    }
    // Mail headers carry no photos — photoUrl starts null and is only ever
    // filled in later, in the renderer, by mergeSuggestions matching this
    // row against a directory hit for the same address.
    return { email: acc.email, name: bestName, count: acc.count, lastUsedAt: acc.lastUsedAt, photoUrl: null }
  })
}

function matchesQuery(c: ContactSuggestion, q: string): boolean {
  if (!q) return true
  if (c.email.toLowerCase().startsWith(q)) return true
  if (c.name) {
    for (const word of c.name.toLowerCase().split(/\s+/)) {
      if (word.startsWith(q)) return true
    }
  }
  return false
}

// Pure filter + rank over an already-aggregated contact list. Ranking:
// same-domain-as-account boost first (skipped for public-provider account
// domains), then count desc, then lastUsedAt desc, then email asc for a
// stable order.
export function rankSuggestions(
  contacts: ContactSuggestion[],
  accountEmail: string,
  query: string,
  limit = 8,
): ContactSuggestion[] {
  const q = query.trim().toLowerCase()
  const accountDomain = domainOf(accountEmail)
  const boostDomain = accountDomain && !PUBLIC_PROVIDERS.has(accountDomain) ? accountDomain : ''

  const boosted = (c: ContactSuggestion): number => (boostDomain && domainOf(c.email) === boostDomain ? 1 : 0)

  return contacts
    .filter((c) => matchesQuery(c, q))
    .sort((a, b) => {
      const ba = boosted(a)
      const bb = boosted(b)
      if (ba !== bb) return bb - ba
      if (a.count !== b.count) return b.count - a.count
      if (a.lastUsedAt !== b.lastUsedAt) return b.lastUsedAt - a.lastUsedAt
      return a.email < b.email ? -1 : a.email > b.email ? 1 : 0
    })
    .slice(0, limit)
}

export function suggestContacts(db: DB, accountId: number, query: string, limit = 8): ContactSuggestion[] {
  const email = accountEmailById(db, accountId)
  return rankSuggestions(aggregateContacts(db, accountId, email), email, query, limit)
}
