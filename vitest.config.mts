/**
 * Vitest configuration for the project's unit tests: runs in a Node
 * environment against tests/**\/*.test.ts, and aliases the `electron` module
 * to a test stub (tests/electron-stub.ts) so main-process code under test
 * doesn't need a real Electron runtime.
 */
import { defineConfig } from 'vitest/config'

export default defineConfig({
  test: {
    environment: 'node',
    include: ['tests/**/*.test.ts'],
    alias: { electron: new URL('./tests/electron-stub.ts', import.meta.url).pathname }
  },
})
