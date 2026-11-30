// Tests: Gmail listMessageStubs — sends labelIds and maxResults parameters correctly.

import { describe, it, expect } from 'vitest'
import { GmailClient } from '../src/main/gmail/client'

const tokens = { getAccessToken: async () => 'tok' }
function jsonRes(body: unknown) {
  return { ok: true, status: 200, text: async () => JSON.stringify(body) } as unknown as Response
}

describe('listMessageStubs', () => {
  it('sends labelIds + maxResults and returns messages + nextPageToken', async () => {
    let seenUrl = ''
    const fetchFn = (async (url: string) => {
      seenUrl = url
      return jsonRes({ messages: [{ id: 'm1', threadId: 't1' }], nextPageToken: 'PAGE2' })
    }) as unknown as typeof fetch
    const client = new GmailClient(tokens, fetchFn)
    const r = await client.listMessageStubs({ labelIds: ['Label_7'], maxResults: 500 })
    expect(r.messages).toEqual([{ id: 'm1', threadId: 't1' }])
    expect(r.nextPageToken).toBe('PAGE2')
    expect(seenUrl).toContain('/messages?')
    expect(seenUrl).toContain('labelIds=Label_7')
    expect(seenUrl).toContain('maxResults=500')
  })

  it('defaults to empty list when Gmail omits messages', async () => {
    const fetchFn = (async () => jsonRes({})) as unknown as typeof fetch
    const client = new GmailClient(tokens, fetchFn)
    const r = await client.listMessageStubs({ labelIds: ['L'] })
    expect(r.messages).toEqual([])
    expect(r.nextPageToken).toBeUndefined()
  })
})
