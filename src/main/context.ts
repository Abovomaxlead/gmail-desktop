/**
 * Defines AppContext, the bag of shared main-process dependencies (DB handle,
 * OAuth client config, token cipher, broadcast function, and the on-demand
 * sync trigger) threaded through index.ts, ipc.ts, and the sync/store layers.
 */

import type { DB } from './store/db'
import type { OAuthClientConfig } from './auth/oauth'
import type { TokenCipher } from './auth/token-cipher'
import type { StoreChangedEvent } from '../shared/types'

export interface AppContext {
  db: DB
  cfg: OAuthClientConfig
  cipher: TokenCipher
  broadcast: (ev: StoreChangedEvent) => void
  /**
   * Runs a full sync pass on demand (F9 / sync-now). Set by index.ts once the
   * sync loop exists; the 'sync:now' IPC handler reads it lazily, so handler
   * registration order doesn't matter.
   */
  syncNow?: () => void
}
