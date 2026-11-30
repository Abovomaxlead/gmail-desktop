/**
 * Main-process service backing the gmailSettings:* IPC surface. Maps between
 * Gmail-native settings shapes and app-facing types (vacation, filters), runs
 * each per-account operation through GmailSettingsClient, and tracks whether the
 * account's OAuth scope is sufficient — converting a 403 insufficient-scope
 * failure into a typed { scopeError: true } result instead of throwing.
 */

import type {
  GmailFilter,
  GmailFilterCriteria,
  GmailSendAs,
  GmailVacationSettings,
} from './api-types'
import type { GmailSettingsClient } from './settings-client'
import { scopeInsufficient, type ScopeError, type SettingsScopeState, type Unavailable } from '../../shared/scope'
import type { SendAsAlias } from '../../shared/sendAs'
import type {
  AutoForwardingStatus,
  FilterRow,
  FilterSpec,
  VacationSettings,
} from '../../shared/types'

export type SettingsResult<T> = T | ScopeError

// --- pure mappers between Gmail-native and app-facing shapes ---

function fromGmailVacation(v: GmailVacationSettings): VacationSettings {
  const out: VacationSettings = {
    enabled: v.enableAutoReply ?? false,
    subject: v.responseSubject ?? '',
    bodyPlainText: v.responseBodyPlainText ?? '',
    restrictToContacts: v.restrictToContacts ?? false,
  }
  if (v.startTime !== undefined) out.startTime = Number(v.startTime)
  if (v.endTime !== undefined) out.endTime = Number(v.endTime)
  return out
}

function toGmailVacation(v: VacationSettings): GmailVacationSettings {
  const out: GmailVacationSettings = {
    enableAutoReply: v.enabled,
    responseSubject: v.subject,
    responseBodyPlainText: v.bodyPlainText,
    restrictToContacts: v.restrictToContacts,
  }
  if (v.startTime !== undefined) out.startTime = String(v.startTime)
  if (v.endTime !== undefined) out.endTime = String(v.endTime)
  return out
}

function fromGmailFilter(f: GmailFilter): FilterRow {
  const c = f.criteria ?? {}
  const criteria: FilterRow['criteria'] = {}
  if (c.from !== undefined) criteria.from = c.from
  if (c.to !== undefined) criteria.to = c.to
  if (c.subject !== undefined) criteria.subject = c.subject
  if (c.query !== undefined) criteria.query = c.query
  if (c.negatedQuery !== undefined) criteria.negatedQuery = c.negatedQuery
  if (c.hasAttachment !== undefined) criteria.hasAttachment = c.hasAttachment
  return {
    id: f.id ?? '',
    criteria,
    actions: {
      addLabelIds: f.action?.addLabelIds ?? [],
      removeLabelIds: f.action?.removeLabelIds ?? [],
    },
  }
}

// verificationStatus only applies to custom "from" addresses: the primary
// address carries none, and a Workspace-domain alias that needs no verification
// reports it as unspecified. So rather than allow-listing 'accepted' we reject
// the three states that genuinely block sending — a send from any of those would
// fail at the API.
const UNSENDABLE_VERIFICATION = new Set(['pending', 'expired', 'rejected'])

function fromGmailSendAs(s: GmailSendAs): SendAsAlias {
  return {
    email: s.sendAsEmail,
    displayName: s.displayName ?? '',
    isPrimary: s.isPrimary ?? false,
    isDefault: s.isDefault ?? false,
    verified: (s.isPrimary ?? false) || !UNSENDABLE_VERIFICATION.has(s.verificationStatus ?? ''),
    signature: s.signature ?? '',
  }
}

function toGmailCriteria(c: FilterSpec['criteria']): GmailFilterCriteria {
  const out: GmailFilterCriteria = {}
  if (c.from !== undefined) out.from = c.from
  if (c.to !== undefined) out.to = c.to
  if (c.subject !== undefined) out.subject = c.subject
  if (c.query !== undefined) out.query = c.query
  if (c.negatedQuery !== undefined) out.negatedQuery = c.negatedQuery
  if (c.hasAttachment !== undefined) out.hasAttachment = c.hasAttachment
  return out
}

// The main-process broker for every gmailSettings:* IPC call. Holds the
// per-account scope state, runs each operation server-first, and converts a
// 403-insufficient-scope failure into a typed { scopeError: true } result
// (marking the account) instead of throwing raw. Every other error still
// throws so the renderer surfaces a real failure.
export class SettingsService {
  private scopeState = new Map<number, SettingsScopeState>()

  constructor(private clientFor: (accountId: number) => GmailSettingsClient) {}

  getScopeState(accountId: number): SettingsScopeState {
    return this.scopeState.get(accountId) ?? 'unknown'
  }

  private async run<T>(accountId: number, op: (c: GmailSettingsClient) => Promise<T>): Promise<SettingsResult<T>> {
    try {
      const r = await op(this.clientFor(accountId))
      this.scopeState.set(accountId, 'ok')
      return r
    } catch (e) {
      if (scopeInsufficient(e)) {
        this.scopeState.set(accountId, 'insufficient')
        return { scopeError: true }
      }
      throw e
    }
  }

  getVacation(accountId: number): Promise<SettingsResult<VacationSettings>> {
    return this.run(accountId, async (c) => fromGmailVacation(await c.getVacation()))
  }

  setVacation(accountId: number, v: VacationSettings): Promise<SettingsResult<VacationSettings>> {
    return this.run(accountId, async (c) => fromGmailVacation(await c.updateVacation(toGmailVacation(v))))
  }

  // Signature lives on the PRIMARY sendAs alias only. With no primary there is
  // nothing to read and PATCHing a non-primary alias would silently edit the
  // wrong address, so we return a typed unavailable result instead.
  getSignature(accountId: number): Promise<SettingsResult<string> | Unavailable> {
    return this.run(accountId, async (c) => {
      const primary = (await c.listSendAs()).find((s) => s.isPrimary)
      if (!primary) return { unavailable: true } as const
      return primary.signature ?? ''
    })
  }

  setSignature(accountId: number, html: string): Promise<SettingsResult<string> | Unavailable> {
    return this.run(accountId, async (c) => {
      const primary = (await c.listSendAs()).find((s) => s.isPrimary)
      if (!primary) return { unavailable: true } as const
      const updated = await c.updatePrimarySignature(primary.sendAsEmail, html)
      return updated.signature ?? html
    })
  }

  // The account's send-as aliases, mapped to the app's SendAsAlias shape. Only
  // the list is exposed: every non-primary alias's signature is read-only for a
  // normal OAuth client (Google restricts patching those to domain-wide-
  // delegated service accounts), so the composer uses these signatures while
  // the General tab keeps editing the primary one through setSignature.
  listSendAs(accountId: number): Promise<SettingsResult<SendAsAlias[]>> {
    return this.run(accountId, async (c) => (await c.listSendAs()).map(fromGmailSendAs))
  }

  listFilters(accountId: number): Promise<SettingsResult<FilterRow[]>> {
    return this.run(accountId, async (c) => (await c.listFilters()).map(fromGmailFilter))
  }

  createFilter(accountId: number, spec: FilterSpec): Promise<SettingsResult<FilterRow>> {
    return this.run(accountId, async (c) =>
      fromGmailFilter(
        await c.createFilter({
          criteria: toGmailCriteria(spec.criteria),
          action: { addLabelIds: spec.actions.addLabelIds, removeLabelIds: spec.actions.removeLabelIds },
        }),
      ),
    )
  }

  deleteFilter(accountId: number, id: string): Promise<SettingsResult<{ ok: true }>> {
    return this.run(accountId, async (c) => {
      await c.deleteFilter(id)
      return { ok: true }
    })
  }

  getImap(accountId: number): Promise<SettingsResult<boolean>> {
    return this.run(accountId, async (c) => (await c.getImap()).enabled ?? false)
  }

  setImap(accountId: number, enabled: boolean): Promise<SettingsResult<boolean>> {
    return this.run(accountId, async (c) => (await c.updateImap({ enabled })).enabled ?? enabled)
  }

  getPop(accountId: number): Promise<SettingsResult<boolean>> {
    // POP is "on" unless its access window is disabled.
    return this.run(accountId, async (c) => (await c.getPop()).accessWindow !== 'disabled')
  }

  setPop(accountId: number, enabled: boolean): Promise<SettingsResult<boolean>> {
    return this.run(accountId, async (c) => {
      const r = await c.updatePop({
        // Enabling POP exposes mail from now on only — never the whole mailbox
        // ('allMail'), which would let a POP client re-download the full
        // archive on first connect.
        accessWindow: enabled ? 'fromNowOn' : 'disabled',
        disposition: 'leaveInInbox',
      })
      return r.accessWindow !== 'disabled'
    })
  }

  getLanguage(accountId: number): Promise<SettingsResult<string>> {
    return this.run(accountId, async (c) => (await c.getLanguage()).displayLanguage ?? '')
  }

  setLanguage(accountId: number, displayLanguage: string): Promise<SettingsResult<string>> {
    return this.run(accountId, async (c) => (await c.updateLanguage(displayLanguage)).displayLanguage ?? displayLanguage)
  }

  getAutoForwarding(accountId: number): Promise<SettingsResult<AutoForwardingStatus>> {
    return this.run(accountId, async (c) => {
      const r = await c.getAutoForwarding()
      const out: AutoForwardingStatus = { enabled: r.enabled ?? false }
      if (r.emailAddress !== undefined) out.emailAddress = r.emailAddress
      if (r.disposition !== undefined) out.disposition = r.disposition
      return out
    })
  }
}
