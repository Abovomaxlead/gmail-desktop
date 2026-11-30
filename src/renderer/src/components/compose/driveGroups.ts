/**
 * Pure helpers behind the Drive picker's card grid: bucketing files into the
 * date sections the grid renders (Today / Yesterday / Earlier this month /
 * Earlier), recognising folders so they can be drilled into rather than
 * inserted, and sizing Drive's file-type icon. No DOM, no API.
 */

import type { DriveFile } from '../../../../shared/types'

export const FOLDER_MIME = 'application/vnd.google-apps.folder'

export function isFolder(file: DriveFile): boolean {
  return file.mimeType === FOLDER_MIME
}

export type DriveGroupKey = 'today' | 'yesterday' | 'thisMonth' | 'earlier'

export interface DriveGroup {
  key: DriveGroupKey
  files: DriveFile[]
}

// Bucket by LOCAL calendar day, not by elapsed hours: a file touched at 23:50
// yesterday is "yesterday" at 00:10 today, even though that is 20 minutes ago.
function startOfLocalDay(ms: number): number {
  const d = new Date(ms)
  d.setHours(0, 0, 0, 0)
  return d.getTime()
}

function bucketFor(modifiedMs: number, nowMs: number): DriveGroupKey {
  const today = startOfLocalDay(nowMs)
  if (modifiedMs >= today) return 'today'
  const yesterday = startOfLocalDay(today - 1)
  if (modifiedMs >= yesterday) return 'yesterday'
  const now = new Date(nowMs)
  const monthStart = new Date(now.getFullYear(), now.getMonth(), 1).getTime()
  return modifiedMs >= monthStart ? 'thisMonth' : 'earlier'
}

// Groups come back in fixed chronological order, and an empty bucket is
// omitted entirely so the grid never renders a heading with nothing under it.
// Order within a group is the caller's (Drive already sorted the response).
export function groupByModified(files: DriveFile[], nowMs: number): DriveGroup[] {
  const order: DriveGroupKey[] = ['today', 'yesterday', 'thisMonth', 'earlier']
  const buckets = new Map<DriveGroupKey, DriveFile[]>()
  for (const file of files) {
    const parsed = Date.parse(file.modifiedTime)
    // An unparseable timestamp must not silently drop the file from the grid.
    const key = Number.isNaN(parsed) ? 'earlier' : bucketFor(parsed, nowMs)
    const bucket = buckets.get(key)
    if (bucket) bucket.push(file)
    else buckets.set(key, [file])
  }
  return order.filter((k) => buckets.has(k)).map((k) => ({ key: k, files: buckets.get(k) as DriveFile[] }))
}

// Drive hands back a 16px icon URL; the same path serves larger variants.
// Returns null for anything that is not a plain http(s) URL so a malformed
// iconLink can never reach an <img src>.
export function driveIconUrl(iconLink: string, size: 16 | 32 | 64): string | null {
  if (!/^https?:\/\//i.test(iconLink)) return null
  return iconLink.replace('/16/', `/${size}/`)
}
