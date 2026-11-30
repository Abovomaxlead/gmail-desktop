// Test fixture: Full thread with messages — multipart MIME with headers, plain text, and HTML.

import type { GmailApiThread } from '../../src/main/gmail/api-types'

const b64 = (s: string): string => Buffer.from(s, 'utf8').toString('base64url')

export const threadFull: GmailApiThread = {
  id: 't1',
  messages: [
    {
      id: 'm1',
      threadId: 't1',
      labelIds: ['INBOX'],
      snippet: 'First message',
      internalDate: '1720000000000',
      payload: {
        mimeType: 'multipart/alternative',
        headers: [
          { name: 'From', value: '"Ada Lovelace" <ada@example.com>' },
          { name: 'To', value: 'luca.manuel@abovomaxlead.nl' },
          { name: 'Subject', value: 'Quarterly numbers' },
          { name: 'Message-ID', value: '<msg-1@example.com>' },
        ],
        parts: [
          { mimeType: 'text/plain', body: { data: b64('Hello plain') } },
          { mimeType: 'text/html', body: { data: b64('<p>Hello <b>html</b></p>') } },
        ],
      },
    },
    {
      id: 'm2',
      threadId: 't1',
      labelIds: ['INBOX', 'UNREAD'],
      snippet: 'Latest reply',
      internalDate: '1720000100000',
      payload: {
        mimeType: 'multipart/mixed',
        headers: [
          { name: 'From', value: 'bob@example.com' },
          { name: 'To', value: '"Ada Lovelace" <ada@example.com>' },
          { name: 'Cc', value: 'luca.manuel@abovomaxlead.nl' },
          { name: 'Subject', value: 'Re: Quarterly numbers' },
          { name: 'Message-ID', value: '<msg-2@example.com>' },
          { name: 'References', value: '<msg-1@example.com>' },
          { name: 'Date', value: 'Tue, 03 Jul 2024 10:15:00 +0000' },
        ],
        parts: [
          {
            mimeType: 'multipart/alternative',
            parts: [
              { mimeType: 'text/plain', body: { data: b64('Reply plain') } },
              { mimeType: 'text/html', body: { data: b64('<p>Reply html</p>') } },
            ],
          },
          {
            mimeType: 'application/pdf',
            filename: 'q3.pdf',
            body: { attachmentId: 'att-1', size: 12345 },
          },
        ],
      },
    },
  ],
}
