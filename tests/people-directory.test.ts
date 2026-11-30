// Tests: People/Directory API — response mapping and contact handling.

import { expect, test } from 'vitest'
import { mapDirectoryResponse, DirectoryApiError, searchDirectory } from '../src/main/google/people'

test('maps first display name + email address to a DirectoryPerson', () => {
  const json = {
    people: [
      {
        names: [{ displayName: 'Ann Smith' }, { displayName: 'A. Smith' }],
        emailAddresses: [{ value: 'ann@corp.com' }],
      },
    ],
  }
  expect(mapDirectoryResponse(json)).toEqual([{ name: 'Ann Smith', email: 'ann@corp.com', photoUrl: null }])
})

test('a person with multiple addresses yields one entry per address', () => {
  const json = {
    people: [
      {
        names: [{ displayName: 'Bob Jones' }],
        emailAddresses: [{ value: 'bob@corp.com' }, { value: 'bob.jones@corp.com' }],
      },
    ],
  }
  expect(mapDirectoryResponse(json)).toEqual([
    { name: 'Bob Jones', email: 'bob@corp.com', photoUrl: null },
    { name: 'Bob Jones', email: 'bob.jones@corp.com', photoUrl: null },
  ])
})

test('missing names are tolerated as null', () => {
  const json = { people: [{ emailAddresses: [{ value: 'noreply@corp.com' }] }] }
  expect(mapDirectoryResponse(json)).toEqual([{ name: null, email: 'noreply@corp.com', photoUrl: null }])
})

test('a person without email addresses is dropped', () => {
  const json = { people: [{ names: [{ displayName: 'Ghost' }] }] }
  expect(mapDirectoryResponse(json)).toEqual([])
})

test('email entries without a value are dropped', () => {
  const json = {
    people: [{ names: [{ displayName: 'Cee' }], emailAddresses: [{}, { value: 'cee@corp.com' }] }],
  }
  expect(mapDirectoryResponse(json)).toEqual([{ name: 'Cee', email: 'cee@corp.com', photoUrl: null }])
})

test('empty people array maps to empty', () => {
  expect(mapDirectoryResponse({ people: [] })).toEqual([])
})

test('response without a people key maps to empty', () => {
  expect(mapDirectoryResponse({})).toEqual([])
})

test('a non-default photo maps to photoUrl on every address for that person', () => {
  const json = {
    people: [
      {
        names: [{ displayName: 'Ann Smith' }],
        emailAddresses: [{ value: 'ann@corp.com' }, { value: 'ann.smith@corp.com' }],
        photos: [{ url: 'https://lh3.googleusercontent.com/a/ann', default: false }],
      },
    ],
  }
  expect(mapDirectoryResponse(json)).toEqual([
    { name: 'Ann Smith', email: 'ann@corp.com', photoUrl: 'https://lh3.googleusercontent.com/a/ann' },
    { name: 'Ann Smith', email: 'ann.smith@corp.com', photoUrl: 'https://lh3.googleusercontent.com/a/ann' },
  ])
})

test('a default-flagged photo (Google placeholder silhouette) maps to null', () => {
  const json = {
    people: [
      {
        names: [{ displayName: 'Bob Jones' }],
        emailAddresses: [{ value: 'bob@corp.com' }],
        photos: [{ url: 'https://lh3.googleusercontent.com/a/default-avatar', default: true }],
      },
    ],
  }
  expect(mapDirectoryResponse(json)).toEqual([{ name: 'Bob Jones', email: 'bob@corp.com', photoUrl: null }])
})

test('no photos array maps to null', () => {
  const json = { people: [{ names: [{ displayName: 'Cee' }], emailAddresses: [{ value: 'cee@corp.com' }] }] }
  expect(mapDirectoryResponse(json)).toEqual([{ name: 'Cee', email: 'cee@corp.com', photoUrl: null }])
})

test('an empty photos array maps to null', () => {
  const json = {
    people: [{ names: [{ displayName: 'Dee' }], emailAddresses: [{ value: 'dee@corp.com' }], photos: [] }],
  }
  expect(mapDirectoryResponse(json)).toEqual([{ name: 'Dee', email: 'dee@corp.com', photoUrl: null }])
})

test('the first photo without a url is tolerated as null', () => {
  const json = {
    people: [{ names: [{ displayName: 'Eve' }], emailAddresses: [{ value: 'eve@corp.com' }], photos: [{ default: false }] }],
  }
  expect(mapDirectoryResponse(json)).toEqual([{ name: 'Eve', email: 'eve@corp.com', photoUrl: null }])
})

function fakeFetch(status: number, body: unknown): { calls: { url: string; init: RequestInit }[]; fn: typeof fetch } {
  const calls: { url: string; init: RequestInit }[] = []
  const fn = (async (url: unknown, init: unknown) => {
    calls.push({ url: String(url), init: init as RequestInit })
    return new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })
  }) as typeof fetch
  return { calls, fn }
}

test('searchDirectory queries the People API with bearer token and abort signal', async () => {
  const { calls, fn } = fakeFetch(200, {
    people: [{ names: [{ displayName: 'Ann Smith' }], emailAddresses: [{ value: 'ann@corp.com' }] }],
  })
  const people = await searchDirectory('tok-123', 'ann', fn)
  const url = new URL(calls[0].url)
  expect(url.origin + url.pathname).toBe('https://people.googleapis.com/v1/people:searchDirectoryPeople')
  expect(url.searchParams.get('query')).toBe('ann')
  expect(url.searchParams.get('readMask')).toBe('names,emailAddresses,photos')
  expect(url.searchParams.get('sources')).toBe('DIRECTORY_SOURCE_TYPE_DOMAIN_PROFILE')
  expect(url.searchParams.get('pageSize')).toBe('10')
  expect((calls[0].init.headers as Record<string, string>).Authorization).toBe('Bearer tok-123')
  expect(calls[0].init.signal).toBeInstanceOf(AbortSignal)
  expect(people).toEqual([{ name: 'Ann Smith', email: 'ann@corp.com', photoUrl: null }])
})

test('searchDirectory throws DirectoryApiError carrying the status on non-2xx', async () => {
  const { fn } = fakeFetch(403, { error: { status: 'PERMISSION_DENIED' } })
  await expect(searchDirectory('tok', 'ann', fn)).rejects.toBeInstanceOf(DirectoryApiError)
  await expect(searchDirectory('tok', 'ann', fn)).rejects.toMatchObject({ status: 403 })
})
