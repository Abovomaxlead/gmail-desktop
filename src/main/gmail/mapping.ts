/**
 * Maps raw Gmail API message/thread payloads into the app's local MessageRow and
 * ThreadRow shapes for storage/display. Handles MIME part traversal (recursively
 * collecting parts to find text/html and text/plain bodies and attachment
 * metadata), base64url decoding, header lookup, and header-date parsing.
 */

import type { GmailApiMessage, GmailApiThread, GmailHeader, GmailPart } from './api-types'
import type { MessageRow, ThreadRow, AttachmentMeta } from '../../shared/types'
import { displayName } from '../../shared/address'

export function decodeBase64Url(data: string): string {
  return Buffer.from(data, 'base64url').toString('utf8')
}

export function headerValue(headers: GmailHeader[] | undefined, name: string): string {
  return headers?.find((h) => h.name.toLowerCase() === name.toLowerCase())?.value ?? ''
}

function collectParts(part: GmailPart | undefined, out: GmailPart[]): void {
  if (!part) return
  out.push(part)
  for (const p of part.parts ?? []) collectParts(p, out)
}

export function parseHeaderDate(value: string): number | null {
  if (!value) return null
  const ms = Date.parse(value)
  return Number.isNaN(ms) ? null : ms
}

export function mapMessage(m: GmailApiMessage): MessageRow {
  const headers = m.payload?.headers
  const parts: GmailPart[] = []
  collectParts(m.payload, parts)

  const bodyOf = (mime: string): string | null => {
    const p = parts.find((x) => x.mimeType === mime && x.body?.data && !x.filename)
    return p?.body?.data ? decodeBase64Url(p.body.data) : null
  }

  const attachments: AttachmentMeta[] = parts
    .filter((p) => p.filename && p.body?.attachmentId)
    .map((p) => ({
      filename: p.filename!,
      mimeType: p.mimeType,
      sizeBytes: p.body?.size ?? 0,
      attachmentId: p.body!.attachmentId!,
    }))

  return {
    id: m.id,
    threadId: m.threadId,
    from: headerValue(headers, 'From'),
    to: headerValue(headers, 'To'),
    cc: headerValue(headers, 'Cc'),
    subject: headerValue(headers, 'Subject'),
    date: Number(m.internalDate ?? 0),
    headerDate: parseHeaderDate(headerValue(headers, 'Date')),
    messageIdHeader: headerValue(headers, 'Message-ID'),
    referencesHeader: headerValue(headers, 'References'),
    bodyHtml: bodyOf('text/html'),
    bodyText: bodyOf('text/plain'),
    attachments,
    labelIds: m.labelIds ?? [],
  }
}

export function mapThread(t: GmailApiThread): { thread: ThreadRow; messages: MessageRow[] } {
  const apiMessages = t.messages ?? []
  const messages = apiMessages.map(mapMessage)
  const labelIds = [...new Set(apiMessages.flatMap((m) => m.labelIds ?? []))]
  const participants = [...new Set(messages.map((r) => displayName(r.from)).filter(Boolean))].join(', ')
  return {
    thread: {
      id: t.id,
      snippet: apiMessages[apiMessages.length - 1]?.snippet ?? '',
      subject: messages[0]?.subject ?? '',
      participants,
      lastMessageAt: Math.max(0, ...messages.map((r) => r.date)),
      unread: labelIds.includes('UNREAD'),
      labelIds,
    },
    messages,
  }
}
