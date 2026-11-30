// Tests: Byte size formatter — formats bytes to human-readable KB/MB/GB units.

import { expect, test } from 'vitest'
import { t } from '../src/renderer/src/i18n'
import { formatSize } from '../src/renderer/src/lib/formatSize'

const cases: [number, string][] = [
  [0, '0 B'],
  [500, '500 B'],
  [1023, '1023 B'],
  [1024, '1 KB'],
  [1536, '1.5 KB'],
  [345_678, '337.6 KB'],
  [1_048_576, '1 MB'],
  [4_404_019, '4.2 MB'],
  [20 * 1024 * 1024, '20 MB'],
  [1_073_741_824, '1 GB'],
  [1_664_299_828, '1.6 GB'],
]

test.each(cases)('formatSize(%i) -> %s', (bytes, expected) => {
  expect(formatSize(bytes, t)).toBe(expected)
})
