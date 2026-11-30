/**
 * Theme resolution shared by the settings store, the renderer hook, and
 * tests. The `theme` setting is one of three values; the *resolved* theme
 * applied to the DOM is only ever 'light' or 'dark', with 'system' consulting
 * the OS prefers-color-scheme signal.
 */
export type ThemeSetting = 'system' | 'light' | 'dark'
export type ResolvedTheme = 'light' | 'dark'

/**
 * Resolve the persisted theme setting to a concrete theme. An explicit
 * 'light'/'dark' setting always wins; only 'system' consults the OS
 * (prefers-color-scheme) signal.
 */
export function resolveTheme(setting: ThemeSetting, osPrefersDark: boolean): ResolvedTheme {
  if (setting === 'system') return osPrefersDark ? 'dark' : 'light'
  return setting
}
