/**
 * Send-as alias model and the pure selection logic around it: which aliases an
 * account may actually send from (sendableAliases), which one a brand-new
 * compose opens with (defaultAlias), and which one a reply should go out from
 * so it leaves via the address the original mail arrived at (aliasForReply).
 * Shared by the main-process settings service and the composer's From picker.
 */

import { emailOf } from './address'

// One row of Gmail's users.settings.sendAs list, reduced to what the app uses.
// `verified` folds Gmail's verificationStatus down to "may we send from this?";
// `signature` is the server-side signature for this alias and is read-only for
// every non-primary address (Gmail only lets domain-wide-delegated service
// accounts patch those), so the app uses it but never writes it.
export interface SendAsAlias {
  email: string
  displayName: string
  isPrimary: boolean
  isDefault: boolean
  verified: boolean
  signature: string
}

/**
 * The aliases the account may send from: verified only, primary first, the rest
 * alphabetical by address. Ordering is stable so the picker never reshuffles
 * between a cache read and a server refresh.
 */
export function sendableAliases(list: SendAsAlias[]): SendAsAlias[] {
  return list
    .filter((a) => a.verified)
    .slice()
    .sort((a, b) => {
      if (a.isPrimary !== b.isPrimary) return a.isPrimary ? -1 : 1
      return a.email.localeCompare(b.email)
    })
}

/**
 * The From address a new compose opens with: Gmail's own default alias, else the
 * primary alias, else the account's own address. Only sendable aliases are ever
 * returned, so a revoked default can't leak into a new message.
 */
export function defaultAlias(list: SendAsAlias[], accountEmail: string): string {
  const sendable = sendableAliases(list)
  const chosen = sendable.find((a) => a.isDefault) ?? sendable.find((a) => a.isPrimary)
  return chosen ? chosen.email : accountEmail
}

/**
 * The From address for a reply: the alias the original message was addressed to,
 * so a mail that arrived at info@ is answered from info@ (Gmail's behavior).
 * `recipients` is every address the original carried in To/Cc/Delivered-To, in
 * any header form ("Name <a@b>" or bare). Falls back to defaultAlias when none
 * of them is a sendable alias.
 */
export function aliasForReply(list: SendAsAlias[], recipients: string[], accountEmail: string): string {
  const sendable = sendableAliases(list)
  const seen = new Set(recipients.map((r) => emailOf(r)))
  const hit = sendable.find((a) => seen.has(a.email.toLowerCase()))
  return hit ? hit.email : defaultAlias(list, accountEmail)
}

/**
 * The alias record for an address, if it is one we may send from. Used by the
 * composer to label the picker and by the send guard to validate a payload.
 */
export function findAlias(list: SendAsAlias[], email: string): SendAsAlias | null {
  const wanted = emailOf(email)
  return sendableAliases(list).find((a) => a.email.toLowerCase() === wanted) ?? null
}

/**
 * May this account send with this From address? The account's own address always
 * qualifies (it is the primary alias even when the cache is empty or the token
 * predates gmail.settings.basic); anything else must be a verified alias.
 * Gmail rejects a send from an unverified address, so the main process checks
 * this *before* enqueueing and reports it in the composer, rather than letting
 * the message sit in the outbox failing.
 */
export function isSendableFrom(list: SendAsAlias[], accountEmail: string, from: string): boolean {
  const wanted = emailOf(from)
  if (!wanted) return false
  if (wanted === emailOf(accountEmail)) return true
  return findAlias(list, wanted) !== null
}
