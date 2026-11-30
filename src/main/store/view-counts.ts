/**
 * Aggregates the per-account sidebar view counts (inbox unread, starred,
 * important, snoozed, sent, drafts, archive, spam, trash, all mail, and the category
 * views) by composing queries from threads.ts, snoozes.ts, and drafts.ts into
 * a single ViewCounts result.
 */

import type { DB } from './db'
import type { ViewCounts } from '../../shared/types'
import { countThreadsByLabel, inboxUnreadCount } from './threads'
import { countSnoozes } from './snoozes'
import { countDrafts } from './drafts'

// Sibling to `unread:counts` (which stays cross-account, for the account
// switcher badge): this is scoped to a single account and drives the
// sidebar's per-view trailing counts. `inbox` is unread-in-inbox, matching
// the design; every other view is a total thread count in that view.
export function getViewCounts(db: DB, accountId: number): ViewCounts {
  return {
    inbox: inboxUnreadCount(db, accountId),
    starred: countThreadsByLabel(db, accountId, 'STARRED'),
    important: countThreadsByLabel(db, accountId, 'IMPORTANT'),
    snoozed: countSnoozes(db, accountId),
    sent: countThreadsByLabel(db, accountId, 'SENT'),
    drafts: countDrafts(db, accountId),
    archive: countThreadsByLabel(db, accountId, 'ARCHIVE'),
    spam: countThreadsByLabel(db, accountId, 'SPAM'),
    trash: countThreadsByLabel(db, accountId, 'TRASH'),
    allmail: countThreadsByLabel(db, accountId, 'ALL'),
    social: countThreadsByLabel(db, accountId, 'CATEGORY_SOCIAL'),
    updates: countThreadsByLabel(db, accountId, 'CATEGORY_UPDATES'),
    forums: countThreadsByLabel(db, accountId, 'CATEGORY_FORUMS'),
    promotions: countThreadsByLabel(db, accountId, 'CATEGORY_PROMOTIONS'),
  }
}
