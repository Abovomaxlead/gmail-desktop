// Tests: Attachment label formatter — generates singular/plural labels for attachment counts.

import { expect, test } from 'vitest'
import { t } from '../src/renderer/src/i18n'
import { attachmentLabel } from '../src/renderer/src/lib/attachmentLabel'

test('singular for exactly one attachment', () => {
  expect(attachmentLabel(1, t)).toBe('1 attachment')
})

test('plural for zero attachments', () => {
  expect(attachmentLabel(0, t)).toBe('0 attachments')
})

test('plural for many attachments', () => {
  expect(attachmentLabel(3, t)).toBe('3 attachments')
})
