/**
 * Fetches a directory contact's Google-hosted avatar photo (with the
 * account's bearer token) and turns it into a data: URL the renderer can put
 * straight into an <img src>, without ever handing the renderer a bearer
 * token or letting it hotlink a Google URL directly. Only allows
 * googleusercontent.com hosts and enforces a 3s fetch timeout.
 */

const ALLOWED_HOST_SUFFIX = 'googleusercontent.com'
const TIMEOUT_MS = 3000

// Security guard: only fetch https:// URLs whose PARSED hostname is exactly
// googleusercontent.com or a subdomain of it. This checks `new URL(url)
// .hostname` — never the raw string — so it can't be fooled by
// substring/lookalike tricks (`googleusercontent.com.evil.com`,
// `evilgoogleusercontent.com`) or userinfo/query tricks that merely contain
// the allowed host somewhere in the URL text
// (`https://googleusercontent.com@evil.com/`, `https://evil.com/?u=...`).
export function isAllowedAvatarUrl(url: string): boolean {
  let parsed: URL
  try {
    parsed = new URL(url)
  } catch {
    return false
  }
  if (parsed.protocol !== 'https:') return false
  const host = parsed.hostname.toLowerCase()
  return host === ALLOWED_HOST_SUFFIX || host.endsWith(`.${ALLOWED_HOST_SUFFIX}`)
}

// Fetches the photo with the account's bearer token, 3s hard cap, and
// returns a `data:` URL — or null on ANY failure (disallowed host, timeout,
// non-2xx, network error), silently. Callers never need to distinguish why;
// composing must keep working with the initials fallback either way.
export async function fetchAvatarDataUrl(
  token: string,
  url: string,
  fetchFn: typeof fetch = fetch,
): Promise<string | null> {
  if (!isAllowedAvatarUrl(url)) return null
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), TIMEOUT_MS)
  try {
    const res = await fetchFn(url, {
      headers: { Authorization: `Bearer ${token}` },
      signal: controller.signal,
    })
    if (!res.ok) return null
    const buf = await res.arrayBuffer()
    const contentType = res.headers.get('content-type') ?? 'image/jpeg'
    return `data:${contentType};base64,${Buffer.from(buf).toString('base64')}`
  } catch {
    return null
  } finally {
    clearTimeout(timer)
  }
}
