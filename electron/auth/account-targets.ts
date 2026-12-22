// Which of the sidebar's accounts an action applies to: linking to the Gmail API, and
// receiving a copy.


//===========================
// Types
//===========================

export interface AccountProfile {
  kind: 'authuser' | 'delegated';
  email: string;
}


//===========================
// Exported functions
//===========================

/**
 * The accounts the health check has anything to say about
 *
 * @param profiles every account in the sidebar, own and delegated
 * @returns own addresses, in the order they were given
 */
export function linkableOwnEmails(profiles: readonly AccountProfile[]): string[] {
  return profiles.filter((p) => p.kind === 'authuser').map((p) => p.email);
}

/**
 * The mailboxes a dragged mail may be copied into
 *
 * @param profiles every account in the sidebar, own and delegated
 * @param source the mailbox the drag came out of, left out; empty when it is not known
 * @returns the addresses that may be offered as a copy target, in sidebar order
 */
export function copyTargetEmails(
  profiles: readonly AccountProfile[],
  source: string,
): string[] {
  return profiles
    .filter((p) => !source || p.email !== source)
    .map((p) => p.email);
}
