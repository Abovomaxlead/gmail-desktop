/**
 * Minimal Drive REST client for the compose "insert from Drive" picker: lists
 * recent files, searches by name, browses folders, and reaches the shared
 * drives the user belongs to — requesting only the fields the picker renders.
 * Every listing follows nextPageToken, bounded, and carries a request timeout.
 * Read-only — the app never downloads, uploads or reshares a file; inserting a
 * Drive file writes a link into the message body.
 */

import type { TokenSource } from '../gmail/client'
import type { DriveFile } from '../../shared/types'

const BASE = 'https://www.googleapis.com/drive/v3/files'
const FIELDS = 'nextPageToken,files(id,name,mimeType,modifiedTime,webViewLink,iconLink,driveId,parents)'
// Discovery reads one field off potentially thousands of rows, so it asks for
// nothing else: a driveId is ~30 bytes where a full row is ~400.
const DRIVE_ID_FIELDS = 'nextPageToken,files(driveId)'
// Drive caps a page at 1000 and returns a token for the rest. Without
// following it, a company Drive silently loses everything past the first
// page — which is how folders that plainly exist went missing from the
// picker. Bounded so a pathological account cannot spin here forever.
const MAX_PAGES = 10
// One page each. Recent is the landing view and wants to be scannable at a
// glance, so it stays short; search and "shared with me" are things you went
// looking for, where a longer list is worth the scroll.
const RECENT_PAGE_SIZE = 24
const TOP_N_PAGE_SIZE = 60
const DISCOVERY_PAGE_SIZE = 1000
const DISCOVERY_MAX_PAGES = 6
// Discovery needs one row per drive, not every row. Once whole pages stop
// revealing a drive we have not already seen, the corpus is saturated and
// scanning further only costs latency.
const SATURATED_PAGES = 2
// A picker that never resolves is worse than one that reports a failure.
const REQUEST_TIMEOUT_MS = 20_000

// Drive v3 hides shared-drive ("Team Drive") content unless a request opts in.
// Without these two flags files.list only ever sees My Drive, which is why the
// picker used to show nothing from company drives even though Gmail's own web
// UI does. They widen the RESULTS, not the permissions: the user still only
// sees drives they are a member of, and the scope is still metadata-only.
const ALL_DRIVES = { includeItemsFromAllDrives: 'true', supportsAllDrives: 'true' }
const FOLDER_MIME = 'application/vnd.google-apps.folder'

export class DriveApiError extends Error {
  constructor(
    message: string,
    public status: number,
  ) {
    super(message)
  }
}

// Drive query strings are single-quoted; a raw apostrophe would terminate the
// literal early. Backslashes are escaped first, so a backslash introduced to
// escape a quote is not itself re-escaped.
function escapeQuery(value: string): string {
  return value.replace(/\\/g, '\\\\').replace(/'/g, "\\'")
}

// Drive's own `orderBy: 'folder,name'`, applied client-side — the shared-drives
// listing is stitched together from several requests, so the server cannot sort
// it as a whole.
function byFolderThenName(a: DriveFile, b: DriveFile): number {
  const rank = (f: DriveFile): number => (f.mimeType === FOLDER_MIME ? 0 : 1)
  return rank(a) - rank(b) || a.name.localeCompare(b.name)
}

export class DriveClient {
  constructor(
    private tokens: TokenSource,
    private fetchFn: typeof fetch = fetch,
  ) {}

  // Yields one page at a time so a caller that only needs to scan (discovery)
  // can stop early instead of buying every page it was allowed.
  private async *pages(
    params: Record<string, string>,
    fields: string,
    maxPages: number,
  ): AsyncGenerator<DriveFile[]> {
    const token = await this.tokens.getAccessToken()
    let pageToken: string | undefined
    for (let page = 0; page < maxPages; page++) {
      const qs = new URLSearchParams({
        fields,
        ...ALL_DRIVES,
        ...params,
        ...(pageToken ? { pageToken } : {}),
      })
      const res = await this.fetchFn(`${BASE}?${qs.toString()}`, {
        headers: { Authorization: `Bearer ${token}` },
        signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
      })
      if (!res.ok) throw new DriveApiError(await res.text(), res.status)
      const body = (await res.json()) as { files?: DriveFile[]; nextPageToken?: string }
      yield body.files ?? []
      if (!body.nextPageToken) return
      pageToken = body.nextPageToken
    }
  }

  private async list(params: Record<string, string>, maxPages = MAX_PAGES): Promise<DriveFile[]> {
    const out: DriveFile[] = []
    for await (const files of this.pages(params, FIELDS, maxPages)) out.push(...files)
    return out
  }

  // Recent, search and "shared with me" are top-N views: the grid shows the
  // newest or best-matching handful and nobody scrolls to file 250. Completing
  // them cost ten sequential round-trips for results never rendered, so they
  // take a single, generous page. Browsing a folder is the opposite — there
  // the user is looking for one specific file, so those listings paginate.
  listRecent(pageSize = RECENT_PAGE_SIZE): Promise<DriveFile[]> {
    return this.list(
      {
        q: 'trashed = false',
        orderBy: 'modifiedTime desc',
        corpora: 'allDrives',
        pageSize: String(pageSize),
      },
      1,
    )
  }

  search(query: string, pageSize = TOP_N_PAGE_SIZE): Promise<DriveFile[]> {
    return this.list(
      {
        q: `name contains '${escapeQuery(query)}' and trashed = false`,
        corpora: 'allDrives',
        pageSize: String(pageSize),
      },
      1,
    )
  }

  // One level of "My Drive". `root` is Drive's alias for the top-level folder,
  // so the same call serves both the root listing and drilling into a folder.
  // Folders sort first so navigation targets are not buried among files.
  listFolder(parentId = 'root', pageSize = 100): Promise<DriveFile[]> {
    return this.list({
      q: `'${escapeQuery(parentId)}' in parents and trashed = false`,
      orderBy: 'folder,name',
      pageSize: String(pageSize),
    })
  }

  // Which shared drives exist, inferred from their contents.
  //
  // drives.list and drives.get both require the restricted drive/drive.readonly
  // scope (verified against Google's discovery document), so the drives cannot
  // be enumerated directly. Every file in a shared drive does carry its
  // driveId, though, so a scan over folders reveals the set.
  //
  // Folders rather than files: they are far rarer, so each page covers more
  // drives per row. Deliberately unsorted — orderBy would make the page ceiling
  // an alphabetical cut across every drive at once, hiding late-alphabet drives
  // entirely.
  private async sharedDriveIds(): Promise<string[]> {
    const ids = new Set<string>()
    let barren = 0
    for await (const files of this.pages(
      {
        q: `mimeType = '${FOLDER_MIME}' and trashed = false`,
        corpora: 'allDrives',
        pageSize: String(DISCOVERY_PAGE_SIZE),
      },
      DRIVE_ID_FIELDS,
      DISCOVERY_MAX_PAGES,
    )) {
      const before = ids.size
      for (const f of files) if (f.driveId !== undefined) ids.add(f.driveId)
      barren = ids.size > before ? 0 : barren + 1
      if (barren >= SATURATED_PAGES) break
    }
    return [...ids]
  }

  // The root contents of every shared drive the user can reach, as one list.
  //
  // The drives are not shown as tiles because they cannot be named: files.get
  // on a shared drive's root returns the generic "Drive", so a drive-level view
  // would be N identical tiles. Their root entries do carry real names.
  //
  // Each drive's root is fetched in its own scoped request, in parallel. That
  // is what makes the listing complete: discovery only has to find a drive
  // once, from anywhere inside it, and the root listing then returns all of it.
  // A drive that cannot be read is skipped rather than failing the whole tab.
  async listSharedDriveFolders(): Promise<DriveFile[]> {
    const ids = await this.sharedDriveIds()
    const roots = await Promise.all(
      ids.map((id) => this.listInDrive(id).catch(() => [] as DriveFile[])),
    )
    return roots.flat().sort(byFolderThenName)
  }

  // One level inside a shared drive. Browsing a shared drive needs its id and
  // corpora=drive; passing the drive id as the parent lists its root.
  listInDrive(driveId: string, parentId?: string, pageSize = 100): Promise<DriveFile[]> {
    return this.list({
      q: `'${escapeQuery(parentId ?? driveId)}' in parents and trashed = false`,
      orderBy: 'folder,name',
      corpora: 'drive',
      driveId,
      pageSize: String(pageSize),
    })
  }

  listSharedWithMe(pageSize = TOP_N_PAGE_SIZE): Promise<DriveFile[]> {
    return this.list(
      {
        q: 'sharedWithMe = true and trashed = false',
        orderBy: 'modifiedTime desc',
        pageSize: String(pageSize),
      },
      1,
    )
  }
}
