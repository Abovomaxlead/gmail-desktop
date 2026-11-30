/**
 * Loads the OAuth client credentials (clientId/clientSecret) from the
 * `oauth.client.json` file shipped alongside the app, throwing a descriptive
 * error if the file is missing or malformed.
 */

import { readFileSync } from 'node:fs'
import path from 'node:path'
import type { OAuthClientConfig } from './oauth'

export function loadOAuthConfig(rootDir: string): OAuthClientConfig {
  const file = path.join(rootDir, 'oauth.client.json')
  let cfg: Partial<OAuthClientConfig>
  try {
    cfg = JSON.parse(readFileSync(file, 'utf8')) as Partial<OAuthClientConfig>
  } catch (e) {
    throw new Error(`Cannot read ${file} — create it with {"clientId": "...", "clientSecret": "..."} (${String(e)})`)
  }
  if (!cfg.clientId || !cfg.clientSecret) {
    throw new Error(`${file} must contain non-empty "clientId" and "clientSecret"`)
  }
  return { clientId: cfg.clientId, clientSecret: cfg.clientSecret }
}
