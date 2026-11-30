/**
 * React hook that applies the app's theme setting (light/dark/system) to the
 * DOM by stamping `data-theme` on <html>, so the CSS token layer can swap
 * palettes. While the setting is 'system', subscribes to and re-applies on
 * OS prefers-color-scheme changes.
 */

import { useLayoutEffect } from 'react'
import { resolveTheme, type ThemeSetting } from '../../../shared/theme'

const DARK_QUERY = '(prefers-color-scheme: dark)'

// Stamp the resolved theme onto <html data-theme> so the token layer in
// index.css can swap palettes. Kept out of App so the OS-follow wiring lives
// in one place.
function apply(setting: ThemeSetting): void {
  const prefersDark = window.matchMedia(DARK_QUERY).matches
  document.documentElement.dataset.theme = resolveTheme(setting, prefersDark)
}

/**
 * Apply `setting` to the DOM, re-applying whenever it changes. While the
 * setting is 'system', subscribe to the OS prefers-color-scheme change event
 * and re-apply live; the subscription is torn down when the setting moves away
 * from 'system' (or on unmount).
 */
export function useTheme(setting: ThemeSetting): void {
  // Layout effect so data-theme is stamped before the browser paints, sparing
  // dark-preferring 'system' users a light flash on first mount.
  useLayoutEffect(() => {
    apply(setting)
    if (setting !== 'system') return
    const mq = window.matchMedia(DARK_QUERY)
    const onChange = (): void => apply('system')
    mq.addEventListener('change', onChange)
    return () => mq.removeEventListener('change', onChange)
  }, [setting])
}
