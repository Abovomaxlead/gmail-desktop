// Which of the sidebar's accounts an action applies to: linking to the Gmail API, and
// receiving a copy.
//
// Only an own account on a work domain is asked to link. One that already holds a token keeps
// working whatever its domain, and a delegated mailbox is never judged here: the relay
// decides about those.


//===========================
// Types
//===========================

export interface AccountProfile {
  kind: 'authuser' | 'delegated';
  email: string;
}


//===========================
// Constants
//===========================

export const LINKABLE_DOMAINS: readonly string[] = ['abovomaxlead.nl', 'media.nl', 'maxlead.com'];


//===========================
// Exported functions
//===========================

/**
 * Whether an own account with this address is asked to link
 *
 * @param email as it came from account detection, so casing and padding are unknown
 * @returns true only for an address on exactly one of LINKABLE_DOMAINS
 */
export function isLinkableDomain(email: string): boolean {
  const address = email.trim().toLowerCase();
  const at = address.lastIndexOf('@');
  return at > 0 && LINKABLE_DOMAINS.includes(address.slice(at + 1));
}

/**
 * The accounts the health check has anything to say about
 *
 * @param profiles every account in the sidebar, own and delegated
 * @param hasToken whether a token is stored for an address
 * @returns own addresses that are linked or asked to link, in the order they were given
 */
export function linkableOwnEmails(
  profiles: readonly AccountProfile[],
  hasToken: (email: string) => boolean,
): string[] {
  return profiles
    .filter((p) => p.kind === 'authuser' && (isLinkableDomain(p.email) || hasToken(p.email)))
    .map((p) => p.email);
}

/**
 * The mailboxes a dragged mail may be copied into
 *
 * @param profiles every account in the sidebar, own and delegated
 * @param source the mailbox the drag came out of, left out; empty when it is not known
 * @param hasToken whether a token is stored for an address
 * @returns every delegated mailbox and every own account that is linked or asked to link, in
 *   sidebar order
 */
export function copyTargetEmails(
  profiles: readonly AccountProfile[],
  source: string,
  hasToken: (email: string) => boolean,
): string[] {
  return profiles
    .filter((p) => p.kind === 'delegated' || isLinkableDomain(p.email) || hasToken(p.email))
    .filter((p) => !source || p.email !== source)
    .map((p) => p.email);
}
