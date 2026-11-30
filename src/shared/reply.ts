/**
 * Builds the reply/reply-all seed (from/to/cc/subject/threading headers) for a
 * message, excluding the current account's own address and its send-as aliases
 * and deduping recipients, plus the conversion from a stored ComposePayload back
 * into a ComposeSeed for reopening a draft.
 */
import type { ComposePayload, ComposeSeed, MessageRow, ThreadRow } from './types'
import { emailOf, splitAddresses } from './address'
import { aliasForReply, type SendAsAlias } from './sendAs'

export interface ReplySeed {
  to: string
  cc: string
  subject: string
  threadId: string
  inReplyTo: string
  references: string
  /** The alias the reply should go out from (bare email). */
  from: string
}

/**
 * Build a reply. `aliases` are the account's sendable send-as aliases: they
 * decide which address the reply leaves from (the one the original was addressed
 * to) and they are excluded from the recipients alongside the account's own
 * address — without them a reply-all to mail that arrived at info@ would be
 * addressed back to info@.
 */
export function replyDraft(
  msg: MessageRow,
  thread: ThreadRow,
  selfEmail: string,
  all: boolean,
  aliases: SendAsAlias[] = [],
): ReplySeed {
  const ours = new Set([selfEmail.toLowerCase(), ...aliases.map((a) => a.email.toLowerCase())])
  const notSelf = (addr: string): boolean => !ours.has(emailOf(addr))

  const to = all ? dedupe([msg.from, ...splitAddresses(msg.to)].filter(notSelf)) : [msg.from]
  const toEmails = new Set(to.map(emailOf))
  const cc = all ? dedupe(splitAddresses(msg.cc).filter(notSelf)).filter((a) => !toEmails.has(emailOf(a))) : []

  return {
    to: to.join(', '),
    cc: cc.join(', '),
    subject: /^re:/i.test(thread.subject) ? thread.subject : `Re: ${thread.subject}`,
    threadId: thread.id,
    inReplyTo: msg.messageIdHeader,
    references: [msg.referencesHeader, msg.messageIdHeader].filter(Boolean).join(' '),
    from: aliasForReply(aliases, [...splitAddresses(msg.to), ...splitAddresses(msg.cc)], selfEmail),
  }
}

export function payloadToSeed(p: ComposePayload): ComposeSeed {
  return {
    // Stored payloads hold a full header form ("Name <a@b>"); the composer's
    // picker works in bare addresses, so a reopened draft keeps its alias.
    from: emailOf(p.from),
    to: p.to.join(', '),
    cc: p.cc.join(', '),
    bcc: p.bcc.join(', '),
    subject: p.subject,
    html: p.html,
    attachments: p.attachments,
    threadId: p.threadId,
    inReplyTo: p.inReplyTo,
    references: p.references,
    labelIds: p.labelIds,
  }
}

function dedupe(addrs: string[]): string[] {
  const seen = new Set<string>()
  const out: string[] = []
  for (const a of addrs) {
    const key = emailOf(a)
    if (!seen.has(key)) {
      seen.add(key)
      out.push(a)
    }
  }
  return out
}
