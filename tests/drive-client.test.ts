// Tests: Drive REST client — query construction, field selection, escaping.

import { expect, test } from 'vitest'
import { DriveClient } from '../src/main/drive/client'
import type { DriveFile } from '../src/shared/types'

const FILE: DriveFile = {
  id: 'f1',
  name: 'Offerte.pdf',
  mimeType: 'application/pdf',
  modifiedTime: '2026-07-20T10:00:00.000Z',
  webViewLink: 'https://drive.google.com/file/d/f1/view',
  iconLink: 'https://drive-thirdparty.googleusercontent.com/16/pdf',
}

function stubFetch(capture: string[]) {
  return async (url: string | URL): Promise<Response> => {
    capture.push(String(url))
    return new Response(JSON.stringify({ files: [FILE] }), { status: 200 })
  }
}

const tokens = { getAccessToken: async () => 'tok' }

// URLSearchParams encodes a space as '+', and decodeURIComponent does NOT turn
// that back into a space. Read parameters through URL.searchParams, which
// applies form-decoding properly.
function param(url: string, key: string): string | null {
  return new URL(url).searchParams.get(key)
}

test('listRecent orders by modifiedTime descending', async () => {
  const urls: string[] = []
  const files = await new DriveClient(tokens, stubFetch(urls) as typeof fetch).listRecent(20)
  expect(files).toEqual([FILE])
  expect(param(urls[0], 'orderBy')).toBe('modifiedTime desc')
  expect(param(urls[0], 'pageSize')).toBe('20')
})

test('listRecent requests exactly the fields the picker renders', async () => {
  const urls: string[] = []
  await new DriveClient(tokens, stubFetch(urls) as typeof fetch).listRecent()
  const fields = param(urls[0], 'fields') ?? ''
  for (const f of ['id', 'name', 'mimeType', 'modifiedTime', 'webViewLink', 'iconLink']) {
    expect(fields).toContain(f)
  }
})

test('search builds a name-contains query', async () => {
  const urls: string[] = []
  await new DriveClient(tokens, stubFetch(urls) as typeof fetch).search('offerte')
  expect(param(urls[0], 'q')).toBe("name contains 'offerte' and trashed = false")
})

test('search escapes single quotes so the query cannot be broken out of', async () => {
  const urls: string[] = []
  await new DriveClient(tokens, stubFetch(urls) as typeof fetch).search("o'brien")
  expect(param(urls[0], 'q')).toBe("name contains 'o\\'brien' and trashed = false")
})

test('trashed files are excluded from a plain listing', async () => {
  const urls: string[] = []
  await new DriveClient(tokens, stubFetch(urls) as typeof fetch).listRecent()
  expect(param(urls[0], 'q')).toBe('trashed = false')
})

test('an api error surfaces its status', async () => {
  const failing = async (): Promise<Response> => new Response('nope', { status: 403 })
  await expect(new DriveClient(tokens, failing as typeof fetch).listRecent()).rejects.toMatchObject({ status: 403 })
})

// --- shared drives ---------------------------------------------------------
// Drive v3 hides shared-drive content unless a request opts in; without these
// flags the picker showed nothing from company drives even though Gmail's web
// UI does.

test('every file listing opts into shared-drive content', async () => {
  for (const call of [
    (c: DriveClient) => c.listRecent(),
    (c: DriveClient) => c.search('x'),
    (c: DriveClient) => c.listFolder('root'),
    (c: DriveClient) => c.listSharedWithMe(),
  ]) {
    const urls: string[] = []
    await call(new DriveClient(tokens, stubFetch(urls) as typeof fetch))
    expect(param(urls[0], 'includeItemsFromAllDrives')).toBe('true')
    expect(param(urls[0], 'supportsAllDrives')).toBe('true')
  }
})

test('recent and search span every drive the user can reach', async () => {
  const recent: string[] = []
  await new DriveClient(tokens, stubFetch(recent) as typeof fetch).listRecent()
  expect(param(recent[0], 'corpora')).toBe('allDrives')

  const search: string[] = []
  await new DriveClient(tokens, stubFetch(search) as typeof fetch).search('q')
  expect(param(search[0], 'corpora')).toBe('allDrives')
})

test('browsing inside a shared drive scopes the query to that drive', async () => {
  const urls: string[] = []
  await new DriveClient(tokens, stubFetch(urls) as typeof fetch).listInDrive('drv1')
  expect(param(urls[0], 'driveId')).toBe('drv1')
  expect(param(urls[0], 'corpora')).toBe('drive')
  // No parent given: the drive id is its own root.
  expect(param(urls[0], 'q')).toBe("'drv1' in parents and trashed = false")
})

test('drilling into a folder inside a shared drive uses the folder as parent', async () => {
  const urls: string[] = []
  await new DriveClient(tokens, stubFetch(urls) as typeof fetch).listInDrive('drv1', 'folder7')
  expect(param(urls[0], 'q')).toBe("'folder7' in parents and trashed = false")
  expect(param(urls[0], 'driveId')).toBe('drv1')
})


// --- shared-drive folders ---------------------------------------------------
// drives.list AND drives.get both require the restricted drive/drive.readonly
// scope (verified against Google's discovery document), and files.get on a
// shared drive root returns the generic name "Drive". So the picker shows the
// drives' top-level FOLDERS, which do carry real names.

function driveFile(over: Partial<DriveFile>): DriveFile {
  return { ...FILE, ...over }
}

function stubPages(capture: string[], pages: { files: DriveFile[]; nextPageToken?: string }[]) {
  let i = 0
  return async (url: string | URL): Promise<Response> => {
    capture.push(String(url))
    const page = pages[Math.min(i++, pages.length - 1)]
    return new Response(JSON.stringify(page), { status: 200 })
  }
}

const FOLDER = 'application/vnd.google-apps.folder'

/**
 * Routes the two request kinds the tab makes: a corpus-wide discovery scan
 * (no driveId param) and one scoped root listing per drive (driveId=X).
 * `discovery` pages are served in order; `roots` is keyed by drive id.
 */
function stubDrives(
  capture: string[],
  discovery: { files: DriveFile[]; nextPageToken?: string }[],
  roots: Record<string, DriveFile[] | { status: number }> = {},
) {
  let i = 0
  return async (url: string | URL): Promise<Response> => {
    const u = String(url)
    capture.push(u)
    const driveId = param(u, 'driveId')
    if (driveId) {
      const root = roots[driveId] ?? []
      if (!Array.isArray(root)) return new Response('denied', { status: root.status })
      return new Response(JSON.stringify({ files: root }), { status: 200 })
    }
    return new Response(JSON.stringify(discovery[Math.min(i++, discovery.length - 1)]), { status: 200 })
  }
}

test('never calls the restricted drives endpoint', async () => {
  const urls: string[] = []
  await new DriveClient(tokens, stubDrives(urls, [{ files: [] }]) as typeof fetch).listSharedDriveFolders()
  expect(urls.every((u) => !u.includes('/drive/v3/drives'))).toBe(true)
})

// The regression the user hit: a drive whose root folders never surfaced in the
// corpus-wide scan contributed nothing at all. Discovery must need only ONE row
// from anywhere inside a drive — however deeply nested — and the drive's root is
// then listed completely, in its own scoped request.
test('a drive discovered from a deeply nested folder still lists its whole root', async () => {
  const urls: string[] = []
  const out = await new DriveClient(
    tokens,
    stubDrives(
      urls,
      [{ files: [driveFile({ id: 'deep', name: 'Sub', driveId: 'dZ', parents: ['someFolder'] })] }],
      { dZ: [driveFile({ id: 'r1', name: 'Zaken', mimeType: FOLDER, driveId: 'dZ', parents: ['dZ'] })] },
    ) as typeof fetch,
  ).listSharedDriveFolders()
  expect(out.map((f) => f.name)).toEqual(['Zaken'])
})

test('every discovered drive gets its own scoped root listing', async () => {
  const urls: string[] = []
  await new DriveClient(
    tokens,
    stubDrives(urls, [
      { files: [driveFile({ driveId: 'dA' }), driveFile({ driveId: 'dB' }), driveFile({ driveId: 'dA' })] },
    ]) as typeof fetch,
  ).listSharedDriveFolders()
  const scoped = urls.filter((u) => param(u, 'driveId'))
  expect(scoped.map((u) => param(u, 'driveId')).sort()).toEqual(['dA', 'dB'])
  expect(scoped.every((u) => param(u, 'corpora') === 'drive')).toBe(true)
})

test('one unreadable drive does not sink the others', async () => {
  const urls: string[] = []
  const out = await new DriveClient(
    tokens,
    stubDrives(urls, [{ files: [driveFile({ driveId: 'dA' }), driveFile({ driveId: 'dB' })] }], {
      dA: { status: 403 },
      dB: [driveFile({ id: 'ok', name: 'Klanten', mimeType: FOLDER })],
    }) as typeof fetch,
  ).listSharedDriveFolders()
  expect(out.map((f) => f.name)).toEqual(['Klanten'])
})

test('results are folders first, then by name', async () => {
  const urls: string[] = []
  const out = await new DriveClient(
    tokens,
    stubDrives(urls, [{ files: [driveFile({ driveId: 'dA' })] }], {
      dA: [
        driveFile({ id: '1', name: 'Zebra', mimeType: FOLDER }),
        driveFile({ id: '2', name: 'Aanbod.pdf' }),
        driveFile({ id: '3', name: 'Abonnementen', mimeType: FOLDER }),
      ],
    }) as typeof fetch,
  ).listSharedDriveFolders()
  expect(out.map((f) => f.name)).toEqual(['Abonnementen', 'Zebra', 'Aanbod.pdf'])
})

// Discovery pays for bytes it never reads otherwise. It also must not sort:
// orderBy turns the page ceiling into an alphabetical cut across every drive
// at once, which is exactly how late-alphabet drives went missing.
test('discovery asks for one field and does not sort', async () => {
  const urls: string[] = []
  await new DriveClient(tokens, stubDrives(urls, [{ files: [] }]) as typeof fetch).listSharedDriveFolders()
  expect(param(urls[0], 'fields')).toBe('nextPageToken,files(driveId)')
  expect(param(urls[0], 'orderBy')).toBeNull()
  expect(param(urls[0], 'corpora')).toBe('allDrives')
  expect(param(urls[0], 'pageSize')).toBe('1000')
})

test('discovery stops once pages stop revealing new drives', async () => {
  const urls: string[] = []
  await new DriveClient(
    tokens,
    stubDrives(urls, [
      { files: [driveFile({ driveId: 'dA' })], nextPageToken: 't1' },
      { files: [driveFile({ driveId: 'dA' })], nextPageToken: 't2' },
      { files: [driveFile({ driveId: 'dA' })], nextPageToken: 't3' },
      { files: [driveFile({ driveId: 'dNEVER' })], nextPageToken: 't4' },
    ]) as typeof fetch,
  ).listSharedDriveFolders()
  // Page 1 finds dA; pages 2 and 3 add nothing, so the scan gives up there.
  expect(urls.filter((u) => !param(u, 'driveId'))).toHaveLength(3)
})

test('an account with no shared drives yields an empty list', async () => {
  const urls: string[] = []
  const out = await new DriveClient(
    tokens,
    stubDrives(urls, [
      { files: [driveFile({ driveId: undefined, parents: ['root'] })] },
    ]) as typeof fetch,
  ).listSharedDriveFolders()
  expect(out).toEqual([])
  expect(urls.filter((u) => param(u, 'driveId'))).toHaveLength(0)
})

test('every request carries an abort signal so a hung call cannot freeze the picker', async () => {
  const signals: (AbortSignal | null | undefined)[] = []
  const spy = async (_u: string | URL, init?: RequestInit): Promise<Response> => {
    signals.push(init?.signal)
    return new Response(JSON.stringify({ files: [] }), { status: 200 })
  }
  await new DriveClient(tokens, spy as typeof fetch).listRecent()
  expect(signals).toHaveLength(1)
  expect(signals[0]).toBeInstanceOf(AbortSignal)
})

// --- pagination -------------------------------------------------------------
// Without following nextPageToken every listing silently stopped at one page,
// which is how folders that plainly exist went missing from the picker.

test('browsing a folder follows nextPageToken and concatenates every page', async () => {
  const urls: string[] = []
  const out = await new DriveClient(
    tokens,
    stubPages(urls, [
      { files: [driveFile({ id: 'a' })], nextPageToken: 't1' },
      { files: [driveFile({ id: 'b' })], nextPageToken: 't2' },
      { files: [driveFile({ id: 'c' })] },
    ]) as typeof fetch,
  ).listFolder('parent')
  expect(out.map((f) => f.id)).toEqual(['a', 'b', 'c'])
  expect(urls).toHaveLength(3)
  expect(param(urls[1], 'pageToken')).toBe('t1')
  expect(param(urls[2], 'pageToken')).toBe('t2')
})

test('requests nextPageToken in fields, or Google never sends one', async () => {
  const urls: string[] = []
  await new DriveClient(tokens, stubPages(urls, [{ files: [] }]) as typeof fetch).listFolder('p')
  expect(param(urls[0], 'fields')).toContain('nextPageToken')
})

test('a server that always returns a token cannot spin forever', async () => {
  const urls: string[] = []
  const out = await new DriveClient(
    tokens,
    stubPages(urls, [{ files: [driveFile({ id: 'x' })], nextPageToken: 'always' }]) as typeof fetch,
  ).listFolder('p')
  expect(urls.length).toBe(10)
  expect(out).toHaveLength(10)
})

// A top-N view is not a listing to be completed: the grid shows the newest or
// best-matching handful and the user never scrolls to file 250. Paginating one
// cost ten sequential round-trips for results nobody looks at, which is what
// made "Recent" slow to open.
test.each([
  ['listRecent', (c: DriveClient) => c.listRecent()],
  ['search', (c: DriveClient) => c.search('offerte')],
  ['listSharedWithMe', (c: DriveClient) => c.listSharedWithMe()],
])('%s takes one page even when more are offered', async (_name, call) => {
  const urls: string[] = []
  const out = await call(
    new DriveClient(
      tokens,
      stubPages(urls, [{ files: [driveFile({ id: 'x' })], nextPageToken: 'more' }]) as typeof fetch,
    ),
  )
  expect(urls).toHaveLength(1)
  expect(out).toHaveLength(1)
})

// Recent is the landing view: a wall of results is worse than a short one you
// can scan. Search and "shared with me" are deliberate lookups and may be long.
test('recent is a short list, not a wall', async () => {
  const urls: string[] = []
  await new DriveClient(tokens, stubPages(urls, [{ files: [] }]) as typeof fetch).listRecent()
  const size = Number(param(urls[0], 'pageSize'))
  expect(size).toBeGreaterThanOrEqual(12)
  expect(size).toBeLessThanOrEqual(30)
})

test('search returns more than the recent landing view', async () => {
  const urls: string[] = []
  const client = new DriveClient(tokens, stubPages(urls, [{ files: [] }]) as typeof fetch)
  await client.listRecent()
  await client.search('offerte')
  expect(Number(param(urls[1], 'pageSize'))).toBeGreaterThan(Number(param(urls[0], 'pageSize')))
})
