/**
 * electron-vite build configuration for the app's three targets: main
 * process and preload (both externalize node_modules deps rather than
 * bundling them) and the React renderer (React + Tailwind CSS Vite plugins).
 */
import { defineConfig, externalizeDepsPlugin } from 'electron-vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'

// `ws` (used by src/main/push/transport.ts) pulls in two OPTIONAL native
// addons — bufferutil and utf-8-validate. They are not installed (and need no
// compiler), and ws falls back to a pure-JS path when they are absent. Left to
// the bundler, Vite turns those optional imports into a hard runtime `throw`
// that crashes the main process on load, so mark them external: the emitted
// `require()` then fails gracefully and ws uses its JS fallback.
const wsOptionalNativeDeps = ['bufferutil', 'utf-8-validate']

export default defineConfig({
  main: {
    plugins: [externalizeDepsPlugin()],
    build: { rollupOptions: { external: wsOptionalNativeDeps } },
  },
  preload: { plugins: [externalizeDepsPlugin()] },
  renderer: { plugins: [react(), tailwindcss()] },
})
