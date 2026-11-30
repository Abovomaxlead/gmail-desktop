/**
 * Gmail REST client for the users.settings.* resources (vacation auto-reply,
 * send-as aliases/signature, filters, IMAP/POP, display language, auto-forwarding
 * status). Extends GmailClient to reuse its shared HTTP/auth/retry machinery,
 * adding only the settings-specific endpoint methods.
 */

import type {
  GmailAutoForwarding,
  GmailFilter,
  GmailFilterAction,
  GmailFilterCriteria,
  GmailImapSettings,
  GmailLanguageSettings,
  GmailPopSettings,
  GmailSendAs,
  GmailVacationSettings,
} from './api-types'
import { GmailClient } from './client'

// A thin wrapper over users.settings.* that reuses GmailClient's HTTP/token
// machinery (bearer auth, 401→refresh→retry, 429/5xx backoff, GmailApiError)
// by extending it — every method delegates to the shared protected request().
// The base URL already ends in /users/me, so settings paths hang off /settings.
export class GmailSettingsClient extends GmailClient {
  getVacation(): Promise<GmailVacationSettings> {
    return this.request('GET', '/settings/vacation')
  }

  updateVacation(v: GmailVacationSettings): Promise<GmailVacationSettings> {
    return this.request('PUT', '/settings/vacation', v)
  }

  async listSendAs(): Promise<GmailSendAs[]> {
    const r = await this.request<{ sendAs?: GmailSendAs[] }>('GET', '/settings/sendAs')
    return r.sendAs ?? []
  }

  getSendAs(sendAsEmail: string): Promise<GmailSendAs> {
    return this.request('GET', `/settings/sendAs/${encodeURIComponent(sendAsEmail)}`)
  }

  // Signature editing on the PRIMARY alias works with gmail.settings.basic;
  // non-primary aliases need domain-wide authority (out of reach).
  updatePrimarySignature(sendAsEmail: string, signature: string): Promise<GmailSendAs> {
    return this.request('PATCH', `/settings/sendAs/${encodeURIComponent(sendAsEmail)}`, { signature })
  }

  async listFilters(): Promise<GmailFilter[]> {
    const r = await this.request<{ filter?: GmailFilter[] }>('GET', '/settings/filters')
    return r.filter ?? []
  }

  createFilter(spec: { criteria: GmailFilterCriteria; action: GmailFilterAction }): Promise<GmailFilter> {
    return this.request('POST', '/settings/filters', spec)
  }

  deleteFilter(id: string): Promise<void> {
    return this.request('DELETE', `/settings/filters/${encodeURIComponent(id)}`)
  }

  getImap(): Promise<GmailImapSettings> {
    return this.request('GET', '/settings/imap')
  }

  updateImap(body: GmailImapSettings): Promise<GmailImapSettings> {
    return this.request('PUT', '/settings/imap', body)
  }

  getPop(): Promise<GmailPopSettings> {
    return this.request('GET', '/settings/pop')
  }

  updatePop(body: GmailPopSettings): Promise<GmailPopSettings> {
    return this.request('PUT', '/settings/pop', body)
  }

  getLanguage(): Promise<GmailLanguageSettings> {
    return this.request('GET', '/settings/language')
  }

  updateLanguage(displayLanguage: string): Promise<GmailLanguageSettings> {
    return this.request('PUT', '/settings/language', { displayLanguage })
  }

  // READ only — updateAutoForwarding needs the restricted gmail.settings.sharing
  // scope, so the Forwarding tab displays status without an editor.
  getAutoForwarding(): Promise<GmailAutoForwarding> {
    return this.request('GET', '/settings/autoForwarding')
  }
}
