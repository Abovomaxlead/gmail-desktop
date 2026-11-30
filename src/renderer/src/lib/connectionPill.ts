/**
 * (Currently disabled/commented out.) Was meant to aggregate every account's
 * connection state into the header's status pill: an amber "Reconnect" pill
 * if any account needs reconnecting, otherwise a green "Active" pill.
 */

// import type { AccountRow } from '../../../shared/types'
// import type { TFunction } from '../i18n'

// export interface ConnectionPill {
//   label: string
//   color: string
// }

// /**
//  * Aggregates every account's connection state into the header's status pill:
//  * amber "Reconnect" if any account needs reconnecting, otherwise green "Active".
//  * `t` is threaded in so the label is localized (tests pass the en translator).
//  */
// export function aggregateConnectionPill(
//   accounts: Pick<AccountRow, 'connectionState'>[],
//   t: TFunction,
// ): ConnectionPill {
//   const needsReconnect = accounts.some((a) => a.connectionState === 'reconnect_needed')
//   return needsReconnect
//     ? { label: t('connection.reconnect'), color: '#b06000' }
//     : { label: t('connection.active'), color: '#1e8e3e' }
// }
