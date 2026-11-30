/**
 * Bulk multi-thread action runner (archive / trash / mark-read) for multi-select in the
 * UI. Applies the corresponding single-thread server-first action from actions.ts to
 * each thread id sequentially, collecting per-thread successes and failures rather than
 * aborting the batch, and notifies once at the end instead of per thread.
 */

import type { DB } from '../store/db'
import type { BulkAction, BulkModifyResult } from '../../shared/types'
import { archiveThread, setThreadReadAction, trashThreadAction, type ThreadActor } from './actions'

// Bulk actions reuse the single-thread server-first operations verbatim, one id
// at a time. Each per-thread op only touches the local store after Google
// accepts it, so a mid-batch failure never leaves the store ahead of reality;
// we simply record the failure and continue with the remaining ids.
export async function bulkModify(
  db: DB,
  accountId: number,
  threadIds: string[],
  action: BulkAction,
  client: ThreadActor,
  notify: () => void,
): Promise<BulkModifyResult> {
  const ok: string[] = []
  const failed: { threadId: string; error: string }[] = []
  const silent = (): void => {} // notify once at the end, not per thread
  for (const threadId of threadIds) {
    try {
      if (action === 'archive') await archiveThread(db, accountId, threadId, client, silent)
      else if (action === 'trash') await trashThreadAction(db, accountId, threadId, client, silent)
      else await setThreadReadAction(db, accountId, threadId, true, client, silent)
      ok.push(threadId)
    } catch (e) {
      failed.push({ threadId, error: e instanceof Error ? e.message : String(e) })
    }
  }
  if (ok.length > 0) notify()
  return { ok, failed }
}
