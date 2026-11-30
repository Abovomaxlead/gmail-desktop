// Tests: Vacation validation — responder payload constraint checking.

import { describe, expect, test } from 'vitest'
import { vacationValidate } from '../src/shared/vacation'
import type { VacationSettings } from '../src/shared/types'

// Pure validation for the vacation-responder payload before a server-first
// updateVacation. Rules (design Decision 5): a DISABLED responder ignores all
// other fields (you can save a blank draft); an ENABLED responder needs a
// non-blank body; if both bounds are set, end must not precede start; a
// missing subject is always allowed (Gmail sends an empty-subject auto-reply).
describe('vacationValidate', () => {
  const base: VacationSettings = {
    enabled: true,
    subject: 'Out of office',
    bodyPlainText: 'Back Monday.',
    restrictToContacts: false,
  }

  const cases: { name: string; v: VacationSettings; expectError: boolean }[] = [
    { name: 'enabled + subject + body + no bounds → ok', v: base, expectError: false },
    {
      name: 'enabled + body but no subject → ok (subject-less allowed)',
      v: { ...base, subject: '' },
      expectError: false,
    },
    {
      name: 'enabled + empty body → error',
      v: { ...base, bodyPlainText: '' },
      expectError: true,
    },
    {
      name: 'enabled + whitespace-only body → error',
      v: { ...base, bodyPlainText: '   \n\t ' },
      expectError: true,
    },
    {
      name: 'enabled + end before start → error',
      v: { ...base, startTime: 2000, endTime: 1000 },
      expectError: true,
    },
    {
      name: 'enabled + end equal to start → ok',
      v: { ...base, startTime: 1000, endTime: 1000 },
      expectError: false,
    },
    {
      name: 'enabled + end after start → ok',
      v: { ...base, startTime: 1000, endTime: 2000 },
      expectError: false,
    },
    {
      name: 'enabled + only startTime (no end) → ok',
      v: { ...base, startTime: 1000 },
      expectError: false,
    },
    {
      name: 'disabled ignores everything (end<start, empty body)',
      v: { ...base, enabled: false, bodyPlainText: '', startTime: 2000, endTime: 1000 },
      expectError: false,
    },
  ]

  for (const { name, v, expectError } of cases) {
    test(name, () => {
      const result = vacationValidate(v)
      if (expectError) {
        expect(typeof result).toBe('string')
        expect((result as string).length).toBeGreaterThan(0)
      } else {
        expect(result).toBeNull()
      }
    })
  }
})
