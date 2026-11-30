// Tests: Theme resolution — OS preference and user setting interaction.

import { expect, test } from 'vitest'
import { resolveTheme, type ResolvedTheme, type ThemeSetting } from '../src/shared/theme'

// Table-driven: the explicit setting always wins; only 'system' consults the OS.
const cases: { setting: ThemeSetting; osPrefersDark: boolean; expected: ResolvedTheme }[] = [
  { setting: 'system', osPrefersDark: true, expected: 'dark' },
  { setting: 'system', osPrefersDark: false, expected: 'light' },
  { setting: 'light', osPrefersDark: true, expected: 'light' },
  { setting: 'dark', osPrefersDark: false, expected: 'dark' },
]

for (const { setting, osPrefersDark, expected } of cases) {
  test(`resolveTheme(${setting}, osPrefersDark=${osPrefersDark}) → ${expected}`, () => {
    expect(resolveTheme(setting, osPrefersDark)).toBe(expected)
  })
}
