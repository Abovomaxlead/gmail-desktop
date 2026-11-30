/**
 * Exposes the app's version (from package.json) as a build-time constant
 * (electron-vite/Vite resolve package.json as a JSON module at bundle time),
 * so both main and renderer can read it with no IPC round-trip.
 */
import pkg from '../../package.json'

export const APP_VERSION: string = pkg.version
