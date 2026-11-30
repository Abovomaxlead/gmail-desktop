// Tests: Scope insufficient — detecting OAuth scope errors from API responses.

import { describe, expect, test } from 'vitest'
import { scopeInsufficient } from '../src/shared/scope'
import { GmailApiError } from '../src/main/gmail/client'

// The predicate is TRUE only when BOTH a 403 status AND an insufficient-scope
// marker are present: Google returns 403 with reason 'insufficientPermissions'
// or the detail 'ACCESS_TOKEN_SCOPE_INSUFFICIENT' when a token lacks
// gmail.settings.basic. Any other 403 (a genuine permission denial) is NOT a
// scope problem and must NOT trigger a reconnect banner.
describe('scopeInsufficient', () => {
  const cases: { name: string; err: unknown; expected: boolean }[] = [
    {
      name: 'GmailApiError 403 with insufficientPermissions in the body',
      err: new GmailApiError(
        'Gmail API GET /settings/vacation failed: 403 {"error":{"code":403,"errors":[{"reason":"insufficientPermissions"}]}}',
        403,
      ),
      expected: true,
    },
    {
      name: 'GmailApiError 403 with ACCESS_TOKEN_SCOPE_INSUFFICIENT',
      err: new GmailApiError(
        'Gmail API GET /settings/imap failed: 403 {"error":{"status":"PERMISSION_DENIED","details":[{"reason":"ACCESS_TOKEN_SCOPE_INSUFFICIENT"}]}}',
        403,
      ),
      expected: true,
    },
    {
      name: 'plain object with status 403 and marker in message',
      err: { status: 403, message: 'ACCESS_TOKEN_SCOPE_INSUFFICIENT' },
      expected: true,
    },
    {
      name: '403 without any scope marker (genuine permission denial)',
      err: new GmailApiError('Gmail API GET /settings/vacation failed: 403 {"error":{"reason":"forbidden"}}', 403),
      expected: false,
    },
    {
      name: '401 with a scope-ish marker but wrong status',
      err: new GmailApiError('Gmail API GET /settings/vacation failed: 401 insufficientPermissions', 401),
      expected: false,
    },
    {
      name: '404 not found',
      err: new GmailApiError('Gmail API GET /settings/vacation failed: 404 {}', 404),
      expected: false,
    },
    { name: 'a non-error string', err: 'boom', expected: false },
    { name: 'null', err: null, expected: false },
    { name: 'undefined', err: undefined, expected: false },
    { name: 'plain Error with no status', err: new Error('network down'), expected: false },
  ]

  for (const { name, err, expected } of cases) {
    test(name, () => {
      expect(scopeInsufficient(err)).toBe(expected)
    })
  }
})
