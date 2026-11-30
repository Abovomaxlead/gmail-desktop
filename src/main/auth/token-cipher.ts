/**
 * Builds a TokenCipher backed by Electron's safeStorage (OS keychain) for
 * encrypting/decrypting stored refresh tokens at rest, falling back to a
 * plaintext no-op cipher (with a warning) when no OS keyring is available.
 */

import { safeStorage } from 'electron'

export interface TokenCipher {
  encrypt(plain: string): Buffer
  decrypt(blob: Buffer): string
}

export function safeStorageCipher(): TokenCipher {
  // safeStorage needs an OS keyring; some WSL/headless setups have none.
  if (!safeStorage.isEncryptionAvailable()) {
    console.warn('[auth] OS keychain unavailable — refresh tokens will be stored UNENCRYPTED')
    return {
      encrypt: (plain) => Buffer.from(plain, 'utf8'),
      decrypt: (blob) => blob.toString('utf8'),
    }
  }
  return {
    encrypt: (plain) => safeStorage.encryptString(plain),
    decrypt: (blob) => safeStorage.decryptString(blob),
  }
}
