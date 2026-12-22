// Text for the reconnect notice, kept pure so a test can hold it to account: the notice
// cannot be dismissed, so an untrue sentence stays on screen until the next release.
//
// An account is in the list either because it was never connected or because its connection
// stopped working, and nothing may claim the second about the first.

import type { ReconnectAccount } from '../lib/reconnect';

export interface ReconnectHeading {
  title: string;
  sub: string;
}

/**
 * The two lines the reconnect notice shows
 *
 * @param accounts
 * @returns {ReconnectHeading} both lines empty for an empty list, which is the one case with
 *   nothing true to say -- the notice itself draws nothing until the first list arrives
 */
export function reconnectHeading(accounts: ReconnectAccount[]): ReconnectHeading {
  if (accounts.length === 0) return { title: '', sub: '' };
  const many = accounts.length > 1;
  const broken = accounts.every((a) => a.everLinked);
  const fresh = accounts.every((a) => !a.everLinked);
  let title: string;
  if (many) {
    title = broken
      ? `${accounts.length} accounts opnieuw verbinden`
      : `${accounts.length} accounts met Gmail verbinden`;
  } else {
    title = fresh ? 'Verbind je account met Gmail' : 'Verbinding met Gmail verlopen';
  }
  let sub: string;
  if (many) sub = 'Zonder verbinding kan er geen mail verplaatst worden.';
  else sub = fresh ? 'Verbind om mail te kunnen verplaatsen.' : 'Verbind opnieuw om mail te kunnen verplaatsen.';
  return { title, sub };
}
