// Test fixture: Thread metadata — minimal Gmail API thread response for unit tests.

import type { GmailApiThread } from '../../src/main/gmail/api-types'

export const threadMetadata: GmailApiThread = {
  id: 't1',
  messages: [
    {
      id: 'm1',
      threadId: 't1',
      labelIds: ['INBOX', 'UNREAD'],
      snippet: 'First message',
      internalDate: '1720000000000',
      payload: {
        mimeType: 'multipart/alternative',
        headers: [
          { name: 'From', value: '"Ada Lovelace" <ada@example.com>' },
          { name: 'To', value: 'luca.manuel@abovomaxlead.nl' },
          { name: 'Subject', value: 'Quarterly numbers' },
        ],
      },
    },
  ],
}
