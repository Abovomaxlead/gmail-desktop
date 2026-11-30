/**
 * Tests for the pure send-as alias logic (shared/sendAs.ts): which aliases are
 * sendable and in what order, which alias a new compose defaults to, which one a
 * reply goes out from, and alias lookup used by the send guard.
 */
import { describe, expect, it } from 'vitest'
import { aliasForReply, defaultAlias, findAlias, sendableAliases, type SendAsAlias } from '../src/shared/sendAs'

function alias(email: string, over: Partial<SendAsAlias> = {}): SendAsAlias {
  return {
    email,
    displayName: '',
    isPrimary: false,
    isDefault: false,
    verified: true,
    signature: '',
    ...over,
  }
}

const PRIMARY = alias('me@corp.com', { isPrimary: true, displayName: 'Me' })
const INFO = alias('info@corp.com', { isDefault: true })
const SALES = alias('sales@corp.com')
const PENDING = alias('new@corp.com', { verified: false })

describe('sendableAliases', () => {
  it('drops unverified aliases', () => {
    expect(sendableAliases([PRIMARY, PENDING]).map((a) => a.email)).toEqual(['me@corp.com'])
  })

  it('puts the primary first, then sorts the rest alphabetically', () => {
    expect(sendableAliases([SALES, INFO, PRIMARY]).map((a) => a.email)).toEqual([
      'me@corp.com',
      'info@corp.com',
      'sales@corp.com',
    ])
  })

  it('does not mutate the input list', () => {
    const list = [SALES, PRIMARY]
    sendableAliases(list)
    expect(list.map((a) => a.email)).toEqual(['sales@corp.com', 'me@corp.com'])
  })

  it('returns nothing when every alias is unverified', () => {
    expect(sendableAliases([PENDING])).toEqual([])
  })
})

describe('defaultAlias', () => {
  it("prefers Gmail's own default alias over the primary", () => {
    expect(defaultAlias([PRIMARY, INFO], 'me@corp.com')).toBe('info@corp.com')
  })

  it('falls back to the primary when no alias is marked default', () => {
    expect(defaultAlias([PRIMARY, SALES], 'me@corp.com')).toBe('me@corp.com')
  })

  it('falls back to the account address on an empty list', () => {
    expect(defaultAlias([], 'me@corp.com')).toBe('me@corp.com')
  })

  it('ignores an unverified default', () => {
    const unverifiedDefault = alias('nope@corp.com', { isDefault: true, verified: false })
    expect(defaultAlias([PRIMARY, unverifiedDefault], 'me@corp.com')).toBe('me@corp.com')
  })
})

describe('aliasForReply', () => {
  it('replies from the alias the mail was addressed to', () => {
    expect(aliasForReply([PRIMARY, SALES], ['sales@corp.com'], 'me@corp.com')).toBe('sales@corp.com')
  })

  it('matches through a display-name header form', () => {
    expect(aliasForReply([PRIMARY, SALES], ['"Sales Team" <sales@corp.com>'], 'me@corp.com')).toBe('sales@corp.com')
  })

  it('matches case-insensitively', () => {
    expect(aliasForReply([PRIMARY, SALES], ['SALES@CORP.COM'], 'me@corp.com')).toBe('sales@corp.com')
  })

  it('falls back to the default alias when no recipient is one of ours', () => {
    expect(aliasForReply([PRIMARY, INFO], ['someone@else.com'], 'me@corp.com')).toBe('info@corp.com')
  })

  it('never replies from an unverified alias', () => {
    expect(aliasForReply([PRIMARY, PENDING], ['new@corp.com'], 'me@corp.com')).toBe('me@corp.com')
  })

  it('prefers the primary when the mail went to several of our aliases', () => {
    expect(aliasForReply([SALES, PRIMARY], ['sales@corp.com', 'me@corp.com'], 'me@corp.com')).toBe('me@corp.com')
  })
})

describe('findAlias', () => {
  it('finds a sendable alias by bare address', () => {
    expect(findAlias([PRIMARY, SALES], 'sales@corp.com')?.email).toBe('sales@corp.com')
  })

  it('finds it through a display-name form', () => {
    expect(findAlias([PRIMARY], 'Me <me@corp.com>')?.email).toBe('me@corp.com')
  })

  it('returns null for an unknown address', () => {
    expect(findAlias([PRIMARY], 'stranger@corp.com')).toBeNull()
  })

  it('returns null for an unverified alias', () => {
    expect(findAlias([PRIMARY, PENDING], 'new@corp.com')).toBeNull()
  })
})
