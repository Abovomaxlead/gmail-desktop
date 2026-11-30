//! Encrypts/decrypts stored refresh tokens at rest. On Windows the bytes are
//! protected with DPAPI (`CryptProtectData`, current-user scope); elsewhere, or
//! when explicitly requested, a plaintext cipher stores UTF-8 bytes unchanged
//! (with a warning). The ciphertext lives in `accounts.refresh_token_enc`.
//! A blob the Electron build wrote with `safeStorage` fails to decrypt here;
//! callers treat that as "reconnect needed".

use std::sync::Arc;

use anyhow::Result;

pub trait TokenCipher: Send + Sync {
    fn encrypt(&self, plain: &str) -> Result<Vec<u8>>;
    fn decrypt(&self, blob: &[u8]) -> Result<String>;
}

/// No-op cipher: tokens are stored as UTF-8. Only for platforms without a keystore.
pub struct PlaintextCipher;

impl TokenCipher for PlaintextCipher {
    fn encrypt(&self, plain: &str) -> Result<Vec<u8>> {
        Ok(plain.as_bytes().to_vec())
    }

    fn decrypt(&self, blob: &[u8]) -> Result<String> {
        Ok(String::from_utf8(blob.to_vec())?)
    }
}

/// The platform cipher: DPAPI on Windows, plaintext (with a warning) elsewhere.
pub fn default_cipher() -> Arc<dyn TokenCipher> {
    #[cfg(windows)]
    {
        Arc::new(dpapi::DpapiCipher)
    }
    #[cfg(not(windows))]
    {
        log::warn!("[auth] no OS keystore integration on this platform — refresh tokens will be stored UNENCRYPTED");
        Arc::new(PlaintextCipher)
    }
}

#[cfg(windows)]
pub use dpapi::DpapiCipher;

#[cfg(windows)]
mod dpapi {
    use anyhow::{Result, anyhow};
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    use windows::core::PCWSTR;

    use super::TokenCipher;

    /// Windows DPAPI, bound to the current user.
    pub struct DpapiCipher;

    /// Frees a DPAPI-allocated output buffer once its bytes were copied out.
    fn take_blob(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        if out.pbData.is_null() {
            return Vec::new();
        }
        // SAFETY: on success DPAPI returns `cbData` readable bytes at `pbData`,
        // allocated with LocalAlloc; we copy them and release the buffer once.
        unsafe {
            let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            let _ = LocalFree(Some(HLOCAL(out.pbData.cast())));
            bytes
        }
    }

    fn blob_of(data: &[u8]) -> Result<CRYPT_INTEGER_BLOB> {
        let len = u32::try_from(data.len()).map_err(|_| anyhow!("token too large for DPAPI"))?;
        Ok(CRYPT_INTEGER_BLOB { cbData: len, pbData: data.as_ptr().cast_mut() })
    }

    impl TokenCipher for DpapiCipher {
        fn encrypt(&self, plain: &str) -> Result<Vec<u8>> {
            let input = blob_of(plain.as_bytes())?;
            let mut out = CRYPT_INTEGER_BLOB::default();
            // SAFETY: `input` points at `plain`, which outlives the call; DPAPI
            // only reads it. `out` receives a buffer `take_blob` frees.
            unsafe {
                CryptProtectData(&input, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
                    .map_err(|e| anyhow!("DPAPI encrypt failed: {e}"))?;
            }
            Ok(take_blob(out))
        }

        fn decrypt(&self, blob: &[u8]) -> Result<String> {
            let input = blob_of(blob)?;
            let mut out = CRYPT_INTEGER_BLOB::default();
            // SAFETY: as in `encrypt`.
            unsafe {
                CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
                    .map_err(|e| anyhow!("DPAPI decrypt failed: {e}"))?;
            }
            Ok(String::from_utf8(take_blob(out))?)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn round_trips_and_does_not_store_plaintext() {
            let c = DpapiCipher;
            let blob = c.encrypt("1//refresh-token-ü").unwrap();
            assert!(!blob.windows(7).any(|w| w == b"refresh"));
            assert_eq!(c.decrypt(&blob).unwrap(), "1//refresh-token-ü");
        }

        #[test]
        fn foreign_blob_fails_to_decrypt() {
            // What an Electron safeStorage blob looks like: a "v10" prefix, not DPAPI.
            assert!(DpapiCipher.decrypt(b"v10\x01\x02\x03notdpapi").is_err());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plaintext_round_trip() {
        let c = PlaintextCipher;
        assert_eq!(c.decrypt(&c.encrypt("rt-1").unwrap()).unwrap(), "rt-1");
    }

    #[test]
    fn default_cipher_round_trips() {
        let c = default_cipher();
        assert_eq!(c.decrypt(&c.encrypt("rt-2").unwrap()).unwrap(), "rt-2");
    }
}
