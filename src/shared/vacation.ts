/**
 * Pure pre-flight validation for the vacation (auto-reply) responder, run
 * before the server-first updateVacation call. Returns a human-readable
 * error string when the payload is not savable, or null when it is: a
 * disabled responder is always savable, an enabled one needs a non-blank
 * body, and an end date (if set) must not precede the start date.
 */
import type { VacationSettings } from './types'
export function vacationValidate(v: VacationSettings): string | null {
  if (!v.enabled) return null
  if (v.bodyPlainText.trim() === '') return 'Add a message before turning the responder on.'
  if (v.startTime !== undefined && v.endTime !== undefined && v.endTime < v.startTime) {
    return 'The last day cannot be before the first day.'
  }
  return null
}
