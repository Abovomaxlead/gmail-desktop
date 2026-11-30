/**
 * Low-level HTTP client for the Gmail REST API. GmailClient wraps `fetch` with
 * bearer-token auth, automatic 401 → token-refresh → retry, exponential backoff on
 * 429/5xx responses, and typed errors (GmailApiError); its protected `request()`
 * is reused (via subclassing) by GmailSettingsClient. Exposes typed methods for
 * threads, messages, labels, drafts, history, sending, and attachments.
 */

import type {
  GmailApiDraft,
  GmailApiLabel,
  GmailApiThread,
  GmailDraftStub,
  GmailHistoryResponse,
  GmailLabelBody,
  GmailLabelPatch,
  GmailMessageStub,
  GmailThreadStub,
} from './api-types'

const BASE = 'https://gmail.googleapis.com/gmail/v1/users/me'
const MAX_ATTEMPTS = 4
const RETRYABLE = new Set([429, 500, 502, 503])

export interface TokenSource {
  getAccessToken(force?: boolean): Promise<string>
}

export class GmailApiError extends Error {
  constructor(
    message: string,
    public status: number,
  ) {
    super(message)
  }
}

export class GmailClient {
  constructor(
    private tokens: TokenSource,
    private fetchFn: typeof fetch = fetch,
    private sleep: (ms: number) => Promise<void> = (ms) => new Promise((r) => setTimeout(r, ms)),
  ) {}

  protected async request<T>(method: string, path: string, body?: unknown): Promise<T> {
    let token = await this.tokens.getAccessToken()
    let refreshed = false
    for (let attempt = 0; ; attempt++) {
      const res = await this.fetchFn(`${BASE}${path}`, {
        method,
        headers: {
          Authorization: `Bearer ${token}`,
          ...(body !== undefined ? { 'Content-Type': 'application/json' } : {}),
        },
        body: body !== undefined ? JSON.stringify(body) : undefined,
      })
      if (res.ok) {
        const text = await res.text()
        return (text ? JSON.parse(text) : undefined) as T
      }
      if (res.status === 401 && !refreshed) {
        refreshed = true
        token = await this.tokens.getAccessToken(true)
        continue
      }
      if (RETRYABLE.has(res.status) && attempt < MAX_ATTEMPTS - 1) {
        await this.sleep(500 * 2 ** attempt)
        continue
      }
      throw new GmailApiError(`Gmail API ${method} ${path} failed: ${res.status} ${await res.text()}`, res.status)
    }
  }

  getProfile(): Promise<{ emailAddress: string; historyId?: string }> {
    return this.request('GET', '/profile')
  }

  listHistory(startHistoryId: string, pageToken?: string): Promise<GmailHistoryResponse> {
    const pt = pageToken ? `&pageToken=${pageToken}` : ''
    return this.request('GET', `/history?startHistoryId=${startHistoryId}${pt}`)
  }

  async listThreadStubs(opts: {
    labelIds?: string[]
    q?: string
    maxResults?: number
    pageToken?: string
  }): Promise<{ threads: GmailThreadStub[]; nextPageToken?: string }> {
    const params = new URLSearchParams()
    for (const l of opts.labelIds ?? []) params.append('labelIds', l)
    if (opts.q) params.set('q', opts.q)
    params.set('maxResults', String(opts.maxResults ?? 50))
    if (opts.pageToken) params.set('pageToken', opts.pageToken)
    const r = await this.request<{ threads?: GmailThreadStub[]; nextPageToken?: string }>(
      'GET',
      `/threads?${params.toString()}`,
    )
    return { threads: r.threads ?? [], nextPageToken: r.nextPageToken }
  }

  async listMessageStubs(opts: {
    labelIds?: string[]
    maxResults?: number
    pageToken?: string
  }): Promise<{ messages: GmailMessageStub[]; nextPageToken?: string }> {
    const params = new URLSearchParams()
    for (const l of opts.labelIds ?? []) params.append('labelIds', l)
    params.set('maxResults', String(opts.maxResults ?? 500))
    if (opts.pageToken) params.set('pageToken', opts.pageToken)
    const r = await this.request<{ messages?: GmailMessageStub[]; nextPageToken?: string }>(
      'GET',
      `/messages?${params.toString()}`,
    )
    return { messages: r.messages ?? [], nextPageToken: r.nextPageToken }
  }

  async listInboxThreads(maxResults = 50): Promise<GmailThreadStub[]> {
    return (await this.listThreadStubs({ labelIds: ['INBOX'], maxResults })).threads
  }

  getMessageRaw(id: string): Promise<{ raw: string }> {
    return this.request('GET', `/messages/${id}?format=raw`)
  }

  getAttachment(messageId: string, attachmentId: string): Promise<{ data: string }> {
    return this.request('GET', `/messages/${messageId}/attachments/${attachmentId}`)
  }

  insertMessage(raw: string, labelIds: string[]): Promise<{ id: string }> {
    // receivedTime (not dateHeader): cross-account copies must sort at the
    // top of the target inbox by insert time. The original Date header stays
    // in the raw MIME untouched, so it remains visible on the message itself.
    return this.request('POST', '/messages?internalDateSource=receivedTime', { raw, labelIds })
  }

  async listLabels(): Promise<GmailApiLabel[]> {
    const r = await this.request<{ labels?: GmailApiLabel[] }>('GET', '/labels')
    return r.labels ?? []
  }

  createLabel(body: GmailLabelBody): Promise<GmailApiLabel> {
    return this.request('POST', '/labels', body)
  }

  updateLabel(id: string, body: GmailLabelPatch): Promise<GmailApiLabel> {
    return this.request('PATCH', `/labels/${id}`, body)
  }

  deleteLabel(id: string): Promise<unknown> {
    return this.request('DELETE', `/labels/${id}`)
  }

  async listDrafts(): Promise<GmailDraftStub[]> {
    const r = await this.request<{ drafts?: GmailDraftStub[] }>('GET', '/drafts?maxResults=100')
    return r.drafts ?? []
  }

  getDraft(id: string): Promise<GmailApiDraft> {
    return this.request('GET', `/drafts/${id}?format=full`)
  }

  createDraft(raw: string, threadId?: string): Promise<{ id: string }> {
    return this.request('POST', '/drafts', { message: threadId ? { raw, threadId } : { raw } })
  }

  updateDraft(id: string, raw: string, threadId?: string): Promise<{ id: string }> {
    return this.request('PUT', `/drafts/${id}`, { message: threadId ? { raw, threadId } : { raw } })
  }

  deleteDraft(id: string): Promise<unknown> {
    return this.request('DELETE', `/drafts/${id}`)
  }

  getThreadMetadata(id: string): Promise<GmailApiThread> {
    const headers = ['Subject', 'From', 'To', 'Date'].map((h) => `metadataHeaders=${h}`).join('&')
    return this.request('GET', `/threads/${id}?format=metadata&${headers}`)
  }

  getThreadFull(id: string): Promise<GmailApiThread> {
    return this.request('GET', `/threads/${id}?format=full`)
  }

  modifyThread(id: string, addLabelIds: string[], removeLabelIds: string[]): Promise<unknown> {
    return this.request('POST', `/threads/${id}/modify`, { addLabelIds, removeLabelIds })
  }

  modifyMessage(id: string, addLabelIds: string[], removeLabelIds: string[]): Promise<unknown> {
    return this.request('POST', `/messages/${id}/modify`, { addLabelIds, removeLabelIds })
  }

  /** The value of a message's RFC-822 Message-ID header (with angle brackets), or null. */
  async getRfc822MessageId(id: string): Promise<string | null> {
    const r = await this.request<{ payload?: { headers?: { name: string; value: string }[] } }>(
      'GET',
      `/messages/${id}?format=metadata&metadataHeaders=Message-ID`,
    )
    const header = r.payload?.headers?.find((h) => h.name.toLowerCase() === 'message-id')
    return header?.value ?? null
  }

  /** Find a message in THIS account by its RFC-822 Message-ID (matches a copy imported from another account). */
  async findMessageIdByRfc822(rfc822MessageId: string): Promise<string | null> {
    const bare = rfc822MessageId.replace(/^<|>$/g, '')
    const params = new URLSearchParams({ q: `rfc822msgid:${bare}`, maxResults: '1' })
    const r = await this.request<{ messages?: { id: string }[] }>('GET', `/messages?${params.toString()}`)
    return r.messages?.[0]?.id ?? null
  }

  trashThread(id: string): Promise<unknown> {
    return this.request('POST', `/threads/${id}/trash`)
  }

  // Undo of trashThread. Gmail has a dedicated endpoint for this: removing the
  // TRASH label via modify is not equivalent, and the local rows were deleted
  // when the thread was trashed, so the caller re-fetches the thread afterwards.
  untrashThread(id: string): Promise<unknown> {
    return this.request('POST', `/threads/${id}/untrash`)
  }

  sendMessage(raw: string, threadId?: string): Promise<{ id: string }> {
    return this.request('POST', '/messages/send', threadId ? { raw, threadId } : { raw })
  }

  getInboxLabel(): Promise<{ threadsUnread: number }> {
    return this.request('GET', '/labels/INBOX')
  }

  watch(topicName: string, labelIds: string[] = ['INBOX']): Promise<{ historyId: string; expiration: string }> {
    return this.request('POST', '/watch', { topicName, labelIds })
  }

  stopWatch(): Promise<void> {
    return this.request('POST', '/stop')
  }
}
