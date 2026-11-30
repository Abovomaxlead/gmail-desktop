/**
 * Applies the "open at login" setting to the OS via Electron's login-item API.
 * No-op on Linux, which has no consistent login-item mechanism behind Electron's API.
 */

import { app } from 'electron'

// Linux (our dev env is WSL) has no consistent login-item mechanism behind
// Electron's API — guarded no-op there. macOS/Windows apply it directly.
export function applyAutoStart(openAtLogin: boolean): void {
  if (process.platform === 'linux') return
  app.setLoginItemSettings({ openAtLogin })
}
