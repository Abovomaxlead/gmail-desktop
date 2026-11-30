/**
 * Tests for the send-as pieces on the main-process side: SettingsService.listSendAs
 * mapping (verification status → sendable, primary/default flags, signatures) and
 * its insufficient-scope path, plus the per-account alias cache round-trip.
 */
import { beforeEach, describe, expect, it } from 'vitest'
import { SettingsService } from '../src/main/gmail/settings-service'
import type { GmailSettingsClient } from '../src/main/gmail/settings-client'
import { isScopeError } from '../src/shared/scope'
import type { SendAsAlias } from '../src/shared/sendAs'
import { clearSendAsCache, getSendAsCache, setSendAsCache } from '../src/main/store/sendas'
import { openDb, type DB } from '../src/main/store/db'

function serviceReturning(sendAs: unknown[]): SettingsService {
  const client = { listSendAs: async () => sendAs } as unknown as GmailSettingsClient
  return new SettingsService(() => client)
}

describe('SettingsService.listSendAs', () => {
  it('maps the Gmail shape onto SendAsAlias', async () => {
    const svc = serviceReturning([
      { sendAsEmail: 'me@corp.com', displayName: 'Me', isPrimary: true, isDefault: true, signature: '<p>hi</p>' },
    ])
    const r = await svc.listSendAs(1)
    expect(r).toEqual([
      {
        email: 'me@corp.com',
        displayName: 'Me',
        isPrimary: true,
        isDefault: true,
        verified: true,
        signature: '<p>hi</p>',
      },
    ])
  })

  it('defaults every absent field', async () => {
    const svc = serviceReturning([{ sendAsEmail: 'bare@corp.com' }])
    expect(await svc.listSendAs(1)).toEqual([
      { email: 'bare@corp.com', displayName: '', isPrimary: false, isDefault: false, verified: true, signature: '' },
    ])
  })

  it('marks pending, expired and rejected aliases unverified', async () => {
    const svc = serviceReturning([
      { sendAsEmail: 'a@corp.com', verificationStatus: 'pending' },
      { sendAsEmail: 'b@corp.com', verificationStatus: 'expired' },
      { sendAsEmail: 'c@corp.com', verificationStatus: 'rejected' },
      { sendAsEmail: 'd@corp.com', verificationStatus: 'accepted' },
    ])
    const r = (await svc.listSendAs(1)) as SendAsAlias[]
    expect(r.map((a) => a.verified)).toEqual([false, false, false, true])
  })

  it('treats an unspecified verification status as sendable', async () => {
    // Workspace-domain aliases need no verification and report it unspecified.
    const svc = serviceReturning([{ sendAsEmail: 'team@corp.com', verificationStatus: 'verificationStatusUnspecified' }])
    const r = (await svc.listSendAs(1)) as SendAsAlias[]
    expect(r[0].verified).toBe(true)
  })

  it('keeps the primary sendable even if it somehow reports pending', async () => {
    const svc = serviceReturning([{ sendAsEmail: 'me@corp.com', isPrimary: true, verificationStatus: 'pending' }])
    const r = (await svc.listSendAs(1)) as SendAsAlias[]
    expect(r[0].verified).toBe(true)
  })

  it('returns a typed scope error when the token lacks gmail.settings.basic', async () => {
    const client = {
      listSendAs: async () => {
        throw Object.assign(new Error('403 insufficientPermissions'), { status: 403 })
      },
    } as unknown as GmailSettingsClient
    const svc = new SettingsService(() => client)
    expect(isScopeError(await svc.listSendAs(1))).toBe(true)
    expect(svc.getScopeState(1)).toBe('insufficient')
  })

  it('rethrows a non-scope failure', async () => {
    const client = {
      listSendAs: async () => {
        throw new Error('500 backend error')
      },
    } as unknown as GmailSettingsClient
    await expect(new SettingsService(() => client).listSendAs(1)).rejects.toThrow('500')
  })
})

describe('send-as cache', () => {
  let db: DB

  const alias: SendAsAlias = {
    email: 'info@corp.com',
    displayName: 'Info',
    isPrimary: false,
    isDefault: true,
    verified: true,
    signature: '<p>sig</p>',
  }

  beforeEach(() => {
    db = openDb(':memory:')
  })

  it('reads back what was written', () => {
    setSendAsCache(db, 1, [alias])
    expect(getSendAsCache(db, 1)).toEqual([alias])
  })

  it('returns an empty list when nothing is cached', () => {
    expect(getSendAsCache(db, 99)).toEqual([])
  })

  it('keeps accounts separate', () => {
    setSendAsCache(db, 1, [alias])
    expect(getSendAsCache(db, 2)).toEqual([])
  })

  it('overwrites on a refresh rather than appending', () => {
    setSendAsCache(db, 1, [alias])
    setSendAsCache(db, 1, [])
    expect(getSendAsCache(db, 1)).toEqual([])
  })

  it('degrades to no aliases on a corrupt row', () => {
    db.prepare(`INSERT INTO settings (key, value) VALUES ('sendas:7', 'not json')`).run()
    expect(getSendAsCache(db, 7)).toEqual([])
  })

  it('drops entries that lost their address', () => {
    db.prepare(`INSERT INTO settings (key, value) VALUES ('sendas:8', ?)`).run(
      JSON.stringify([{ displayName: 'nameless' }, alias]),
    )
    expect(getSendAsCache(db, 8)).toEqual([alias])
  })

  it('clears an account’s cache', () => {
    setSendAsCache(db, 1, [alias])
    clearSendAsCache(db, 1)
    expect(getSendAsCache(db, 1)).toEqual([])
  })
})
