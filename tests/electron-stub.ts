// Test helper: Electron module stubs — provides fake shell, safeStorage, Notification, BrowserWindow.

export const shell = { openExternal: async (_url: string) => {} }
export const safeStorage = {
  isEncryptionAvailable: () => false,
  encryptString: (s: string) => Buffer.from(s, 'utf8'),
  decryptString: (b: Buffer) => b.toString('utf8'),
}

export class Notification {
  constructor(_opts: { title: string; body: string }) {}
  on(_event: string, _listener: (...args: unknown[]) => void): void {}
  show(): void {}
}

export class BrowserWindow {
  static getAllWindows(): BrowserWindow[] {
    return []
  }
  show(): void {}
  focus(): void {}
  webContents = { send: (_channel: string, ..._args: unknown[]) => {} }
}

// Minimal stubs so main-process modules that import these names resolve under
// vitest. Their Electron wiring is never exercised in unit tests (only the
// pure predicates are), so the shapes here need only satisfy the import.
export const app = { getName: () => 'gmail-native' }
export const ipcMain = {
  handle: (_channel: string, _listener: (...args: unknown[]) => unknown) => {},
  removeHandler: (_channel: string) => {},
}
export const session = {
  fromPartition: (_partition: string) => ({
    setUserAgent: (_ua: string) => {},
    getUserAgent: () => '',
    setPermissionRequestHandler: (_fn: unknown) => {},
    setPermissionCheckHandler: (_fn: unknown) => {},
  }),
}
export class WebContentsView {
  webContents = {
    loadURL: (_url: string) => Promise.resolve(),
    getUserAgent: () => '',
    setWindowOpenHandler: (_fn: unknown) => {},
    on: (_event: string, _listener: (...args: unknown[]) => void) => {},
  }
  setBounds(_bounds: { x: number; y: number; width: number; height: number }): void {}
}
