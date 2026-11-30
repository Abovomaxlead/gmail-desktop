// Tests: Avatar URL validation — validates HTTPS googleusercontent.com URLs for security.

import { afterEach, expect, test, vi } from 'vitest'
import { fetchAvatarDataUrl, isAllowedAvatarUrl } from '../src/main/google/avatar'

test('accepts an https googleusercontent.com URL', () => {
  expect(isAllowedAvatarUrl('https://lh3.googleusercontent.com/a/photo')).toBe(true)
})

test('accepts a bare (apex) googleusercontent.com host', () => {
  expect(isAllowedAvatarUrl('https://googleusercontent.com/a/photo')).toBe(true)
})

test('rejects http (non-https)', () => {
  expect(isAllowedAvatarUrl('http://lh3.googleusercontent.com/a/photo')).toBe(false)
})

test('rejects a host that merely contains googleusercontent.com as a substring', () => {
  expect(isAllowedAvatarUrl('https://googleusercontent.com.evil.com/a/photo')).toBe(false)
})

test('rejects a lookalike host without the required dot boundary', () => {
  expect(isAllowedAvatarUrl('https://evilgoogleusercontent.com/a/photo')).toBe(false)
})

test('rejects a userinfo trick where the allowed host is only credentials', () => {
  expect(isAllowedAvatarUrl('https://googleusercontent.com@evil.com/a/photo')).toBe(false)
})

test('rejects a query-string trick where the allowed host is only a query value', () => {
  expect(isAllowedAvatarUrl('https://evil.com/?u=googleusercontent.com')).toBe(false)
})

test('rejects a malformed URL', () => {
  expect(isAllowedAvatarUrl('not a url')).toBe(false)
})

test('rejects a non-http(s) scheme entirely', () => {
  expect(isAllowedAvatarUrl('javascript:alert(1)')).toBe(false)
})

function fakeFetch(
  status: number,
  // Uint8Array<ArrayBuffer>: a bare Uint8Array widens to ArrayBufferLike
  // under TS 7, which is not assignable to BodyInit (same fix as download.ts).
  body: Uint8Array<ArrayBuffer>,
  contentType = 'image/png',
): { calls: { url: string; init: RequestInit }[]; fn: typeof fetch } {
  const calls: { url: string; init: RequestInit }[] = []
  const fn = (async (url: unknown, init: unknown) => {
    calls.push({ url: String(url), init: init as RequestInit })
    return new Response(body, { status, headers: { 'Content-Type': contentType } })
  }) as typeof fetch
  return { calls, fn }
}

test('fetches an allowed URL with the bearer token and returns a data URL', async () => {
  const bytes = new Uint8Array([1, 2, 3, 4])
  const { calls, fn } = fakeFetch(200, bytes, 'image/png')
  const result = await fetchAvatarDataUrl('tok-123', 'https://lh3.googleusercontent.com/a/photo', fn)
  expect((calls[0].init.headers as Record<string, string>).Authorization).toBe('Bearer tok-123')
  expect(calls[0].init.signal).toBeInstanceOf(AbortSignal)
  expect(result).toBe(`data:image/png;base64,${Buffer.from(bytes).toString('base64')}`)
})

test('a disallowed host is rejected without ever fetching', async () => {
  const { calls, fn } = fakeFetch(200, new Uint8Array([1]))
  const result = await fetchAvatarDataUrl('tok', 'https://evil.com/a/photo', fn)
  expect(result).toBeNull()
  expect(calls).toHaveLength(0)
})

test('a non-2xx response resolves to null, not a throw', async () => {
  const { fn } = fakeFetch(404, new Uint8Array([]))
  const result = await fetchAvatarDataUrl('tok', 'https://lh3.googleusercontent.com/a/missing', fn)
  expect(result).toBeNull()
})

test('a network error resolves to null, not a throw', async () => {
  const fn = (async () => {
    throw new TypeError('network down')
  }) as typeof fetch
  const result = await fetchAvatarDataUrl('tok', 'https://lh3.googleusercontent.com/a/photo', fn)
  expect(result).toBeNull()
})

test('a hung fetch times out at 3s and resolves to null', async () => {
  vi.useFakeTimers()
  try {
    const fn = ((_url: unknown, init: unknown) => {
      return new Promise((_resolve, reject) => {
        const signal = (init as RequestInit).signal
        signal?.addEventListener('abort', () => {
          const err = new Error('aborted')
          err.name = 'AbortError'
          reject(err)
        })
      })
    }) as typeof fetch
    const promise = fetchAvatarDataUrl('tok', 'https://lh3.googleusercontent.com/a/photo', fn)
    await vi.advanceTimersByTimeAsync(3000)
    await expect(promise).resolves.toBeNull()
  } finally {
    vi.useRealTimers()
  }
})

afterEach(() => {
  vi.useRealTimers()
})
