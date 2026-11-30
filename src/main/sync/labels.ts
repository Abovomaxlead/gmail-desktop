/**
 * Label list sync: fetches the account's full label set from Gmail and replaces the
 * local label table wholesale, skipping the write (and notify) if Gmail returns an
 * empty list to avoid clobbering local state on a transient empty response.
 */

import type { DB } from '../store/db'
import type { GmailApiLabel } from '../gmail/api-types'
import { replaceLabels } from '../store/labels'

export async function syncLabels(
  db: DB,
  accountId: number,
  client: { listLabels(): Promise<GmailApiLabel[]> },
  notify: () => void,
): Promise<void> {
  const labels = await client.listLabels()
  if (labels.length === 0) return
  replaceLabels(db, accountId, labels)
  notify()
}
