/**
 * Google People API client for Workspace directory autocomplete: calls
 * people:searchDirectoryPeople with a bearer token and maps the raw response
 * into flat DirectoryPerson entries (one per email address) for the compose
 * recipient autocomplete feature.
 */

import type { DirectoryPerson } from '../../shared/types'

// Google People API directory search (people:searchDirectoryPeople). The
// wire shape covers only what we read — every level may be missing.
export interface SearchDirectoryResponse {
  people?: {
    names?: { displayName?: string }[]
    emailAddresses?: { value?: string }[]
    photos?: { url?: string; default?: boolean }[]
  }[]
}

// Pure mapper: one DirectoryPerson per email address value. A person's
// first display name applies to all their addresses; nameless people are
// kept (null name), address-less people are dropped. A person's first photo
// applies to all their addresses too, EXCEPT when it's flagged `default`
// (Google's placeholder silhouette for people with no real photo) or has no
// url — both map to null rather than a link to a generic icon.
export function mapDirectoryResponse(json: SearchDirectoryResponse): DirectoryPerson[] {
  const out: DirectoryPerson[] = []
  for (const p of json.people ?? []) {
    const name = p.names?.[0]?.displayName ?? null
    const photo = p.photos?.[0]
    const photoUrl = photo && !photo.default && photo.url ? photo.url : null
    for (const a of p.emailAddresses ?? []) {
      if (a.value) out.push({ name, email: a.value, photoUrl })
    }
  }
  return out
}

const SEARCH_URL = 'https://people.googleapis.com/v1/people:searchDirectoryPeople'
const TIMEOUT_MS = 3000

export class DirectoryApiError extends Error {
  constructor(
    message: string,
    public status: number,
  ) {
    super(message)
  }
}

// Thin fetch wrapper with a hard 3s cap. Throws (DirectoryApiError on
// non-2xx, AbortError on timeout, TypeError on network trouble) — the IPC
// layer catches EVERYTHING and degrades to [] so composing never breaks.
export async function searchDirectory(
  token: string,
  query: string,
  fetchFn: typeof fetch = fetch,
): Promise<DirectoryPerson[]> {
  const params = new URLSearchParams({
    query,
    readMask: 'names,emailAddresses,photos',
    sources: 'DIRECTORY_SOURCE_TYPE_DOMAIN_PROFILE',
    pageSize: '10',
  })
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), TIMEOUT_MS)
  try {
    const res = await fetchFn(`${SEARCH_URL}?${params.toString()}`, {
      headers: { Authorization: `Bearer ${token}` },
      signal: controller.signal,
    })
    if (!res.ok) throw new DirectoryApiError(`directory search failed: ${res.status}`, res.status)
    return mapDirectoryResponse((await res.json()) as SearchDirectoryResponse)
  } finally {
    clearTimeout(timer)
  }
}
