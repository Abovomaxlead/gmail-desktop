/**
 * TypeScript shapes mirroring the raw Gmail REST API (messages, threads, labels,
 * drafts, history, and users.settings.* resources). Pure type definitions with no
 * logic; consumed by client.ts, settings-client.ts, mapping.ts, and settings-service.ts
 * to type requests/responses before mapping them to the app's own shared types.
 */

export interface GmailHeader {
  name: string
  value: string
}

export interface GmailPart {
  mimeType: string
  filename?: string
  headers?: GmailHeader[]
  body?: { data?: string; attachmentId?: string; size?: number }
  parts?: GmailPart[]
}

export interface GmailApiMessage {
  id: string
  threadId: string
  labelIds?: string[]
  snippet?: string
  internalDate?: string
  payload?: GmailPart
}

export interface GmailApiThread {
  id: string
  messages?: GmailApiMessage[]
}

export interface GmailThreadStub {
  id: string
  snippet?: string
}

export interface GmailMessageStub {
  id: string
  threadId: string
}

export interface GmailHistoryMessageStub {
  id: string
  threadId: string
  labelIds?: string[]
}

export interface GmailHistoryRecord {
  id: string
  messagesAdded?: { message: GmailHistoryMessageStub }[]
  messagesDeleted?: { message: GmailHistoryMessageStub }[]
  labelsAdded?: { message: GmailHistoryMessageStub; labelIds: string[] }[]
  labelsRemoved?: { message: GmailHistoryMessageStub; labelIds: string[] }[]
}

export interface GmailHistoryResponse {
  history?: GmailHistoryRecord[]
  nextPageToken?: string
  historyId: string
}

export type LabelListVisibility = 'labelShow' | 'labelShowIfUnread' | 'labelHide'
export type MessageListVisibility = 'show' | 'hide'

export interface GmailApiLabel {
  id: string
  name: string
  type: 'system' | 'user'
  color?: { backgroundColor: string; textColor: string }
  labelListVisibility?: LabelListVisibility
  messageListVisibility?: MessageListVisibility
}

// Body for labels.create (name required).
export interface GmailLabelBody {
  name: string
  color?: { backgroundColor: string; textColor: string }
}

// Body for labels.patch — every field optional (Gmail merges provided fields).
export interface GmailLabelPatch {
  name?: string
  color?: { backgroundColor: string; textColor: string }
  labelListVisibility?: LabelListVisibility
  messageListVisibility?: MessageListVisibility
}

export interface GmailDraftStub {
  id: string
  message: { id: string; threadId: string }
}

export interface GmailApiDraft {
  id: string
  message: GmailApiMessage
}

// --- users.settings.* shapes (Gmail-native; the settings service maps these
// to/from the app-facing shapes in src/shared/types) ---

export interface GmailVacationSettings {
  enableAutoReply?: boolean
  responseSubject?: string
  responseBodyPlainText?: string
  responseBodyHtml?: string
  restrictToContacts?: boolean
  restrictToDomain?: boolean
  // Gmail carries these as string-encoded epoch milliseconds.
  startTime?: string
  endTime?: string
}

export interface GmailFilterCriteria {
  from?: string
  to?: string
  subject?: string
  query?: string
  negatedQuery?: string
  hasAttachment?: boolean
  excludeChats?: boolean
  size?: number
  sizeComparison?: string
}

export interface GmailFilterAction {
  addLabelIds?: string[]
  removeLabelIds?: string[]
  forward?: string
}

export interface GmailFilter {
  id?: string
  criteria?: GmailFilterCriteria
  action?: GmailFilterAction
}

export interface GmailSendAs {
  sendAsEmail: string
  displayName?: string
  signature?: string
  isPrimary?: boolean
  isDefault?: boolean
  // 'accepted' | 'pending' | 'expired' | 'rejected' | 'verificationStatusUnspecified'.
  // Absent for the primary address, which needs no verification.
  verificationStatus?: string
}

export interface GmailImapSettings {
  enabled?: boolean
  autoExpunge?: boolean
  expungeBehavior?: string
  maxFolderSize?: number
}

export interface GmailPopSettings {
  accessWindow?: string
  disposition?: string
}

export interface GmailLanguageSettings {
  displayLanguage?: string
}

export interface GmailAutoForwarding {
  enabled?: boolean
  emailAddress?: string
  disposition?: string
}
