//! Per-account access-token provider: caches the current access token in
//! memory, refreshes it from the stored encrypted refresh token when expired
//! (coalescing concurrent refreshes into one in-flight request), and flags the
//! account as needing reconnect, through the `RefreshTokenStore` it is given,
//! when Google reports the refresh token invalid or the blob cannot be
//! decrypted (e.g. an Electron `safeStorage` blob).

use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use super::oauth::TokenRefresher;
use super::token_cipher::TokenCipher;
use crate::error::{ErrorKind, GoogleError, GoogleResult};
use crate::gmail::client::TokenSource;

/// Refresh this long before the token actually expires.
const EXPIRY_MARGIN: Duration = Duration::from_secs(60);

/// Persistence the provider needs; implemented by the backend over gn-store.
pub trait RefreshTokenStore: Send + Sync {
    /// The encrypted refresh token, `None` when the account has none.
    fn refresh_token_enc(&self, account_id: i64) -> Option<Vec<u8>>;
    /// Persist `connection_state = reconnect_needed` for the account.
    fn mark_reconnect_needed(&self, account_id: i64);
}

struct Cached {
    token: String,
    expires_at: Instant,
}

#[derive(Default)]
struct State {
    cached: Option<Cached>,
    /// Bumped after every refresh attempt so callers queued behind one in
    /// flight share its outcome instead of firing their own request.
    generation: u64,
    last_error: Option<GoogleError>,
}

pub struct AccountTokenProvider {
    account_id: i64,
    store: Arc<dyn RefreshTokenStore>,
    refresher: Arc<dyn TokenRefresher>,
    cipher: Arc<dyn TokenCipher>,
    /// Called after the account was flagged `reconnect_needed` (broadcast to the UI).
    notify: Arc<dyn Fn() + Send + Sync>,
    state: Mutex<State>,
    refresh_lock: Mutex<()>,
}

impl AccountTokenProvider {
    pub fn new(
        account_id: i64,
        store: Arc<dyn RefreshTokenStore>,
        refresher: Arc<dyn TokenRefresher>,
        cipher: Arc<dyn TokenCipher>,
        notify: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self { account_id, store, refresher, cipher, notify, state: Mutex::default(), refresh_lock: Mutex::new(()) }
    }

    /// Prime the cache with a freshly minted token (right after the consent flow).
    pub fn seed(&self, access_token: &str, expires_in_secs: u64) {
        let mut st = self.state.lock();
        st.cached = Some(Cached {
            token: access_token.to_owned(),
            expires_at: Instant::now() + Duration::from_secs(expires_in_secs),
        });
        st.last_error = None;
    }

    fn cached_fresh(&self) -> Option<String> {
        let st = self.state.lock();
        st.cached
            .as_ref()
            .filter(|c| Instant::now() + EXPIRY_MARGIN < c.expires_at)
            .map(|c| c.token.clone())
    }

    fn refresh(&self) -> GoogleResult<String> {
        let Some(enc) = self.store.refresh_token_enc(self.account_id) else {
            return Err(GoogleError::auth_needed(format!("account {} has no refresh token", self.account_id)));
        };
        let refresh_token = match self.cipher.decrypt(&enc) {
            Ok(t) => t,
            Err(e) => {
                log::warn!("[auth] account {}: stored refresh token cannot be decrypted: {e}", self.account_id);
                return Err(self.flag_reconnect());
            }
        };
        match self.refresher.refresh_access_token(&refresh_token) {
            Ok(t) => {
                self.seed(&t.access_token, t.expires_in);
                Ok(t.access_token)
            }
            Err(e) if e.kind == ErrorKind::InvalidGrant => Err(self.flag_reconnect()),
            Err(e) => Err(e),
        }
    }

    fn flag_reconnect(&self) -> GoogleError {
        self.store.mark_reconnect_needed(self.account_id);
        (self.notify)();
        GoogleError::auth_needed(format!("account {} needs reconnect", self.account_id))
    }
}

impl TokenSource for AccountTokenProvider {
    fn access_token(&self, force: bool) -> GoogleResult<String> {
        if !force && let Some(t) = self.cached_fresh() {
            return Ok(t);
        }
        let seen = self.state.lock().generation;
        let _in_flight = self.refresh_lock.lock();
        {
            let st = self.state.lock();
            if st.generation != seen {
                // Someone refreshed while we waited: share their outcome.
                return match (&st.last_error, &st.cached) {
                    (Some(e), _) => Err(e.clone()),
                    (None, Some(c)) => Ok(c.token.clone()),
                    (None, None) => Err(GoogleError::auth_needed("no access token")),
                };
            }
        }
        let result = self.refresh();
        let mut st = self.state.lock();
        st.generation += 1;
        st.last_error = result.as_ref().err().cloned();
        result
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::auth::oauth::TokenResponse;
    use crate::auth::token_cipher::PlaintextCipher;

    struct Store {
        enc: Option<Vec<u8>>,
        flagged: AtomicUsize,
    }

    impl RefreshTokenStore for Store {
        fn refresh_token_enc(&self, _: i64) -> Option<Vec<u8>> {
            self.enc.clone()
        }
        fn mark_reconnect_needed(&self, _: i64) {
            self.flagged.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct Refresher {
        calls: AtomicUsize,
        delay: Duration,
        result: Box<dyn Fn(usize) -> GoogleResult<TokenResponse> + Send + Sync>,
    }

    impl TokenRefresher for Refresher {
        fn refresh_access_token(&self, _: &str) -> GoogleResult<TokenResponse> {
            let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
            std::thread::sleep(self.delay);
            (self.result)(n)
        }
    }

    fn ok_refresher(delay: Duration) -> Arc<Refresher> {
        Arc::new(Refresher {
            calls: AtomicUsize::new(0),
            delay,
            result: Box::new(|n| {
                Ok(TokenResponse { access_token: format!("at-{n}"), refresh_token: None, expires_in: 3600 })
            }),
        })
    }

    fn provider(refresher: Arc<Refresher>, enc: Option<Vec<u8>>) -> (AccountTokenProvider, Arc<Store>, Arc<AtomicUsize>) {
        let store = Arc::new(Store { enc, flagged: AtomicUsize::new(0) });
        let notified = Arc::new(AtomicUsize::new(0));
        let n = notified.clone();
        let p = AccountTokenProvider::new(
            1,
            store.clone(),
            refresher,
            Arc::new(PlaintextCipher),
            Arc::new(move || {
                n.fetch_add(1, Ordering::SeqCst);
            }),
        );
        (p, store, notified)
    }

    #[test]
    fn refreshes_once_and_caches_until_forced() {
        let r = ok_refresher(Duration::ZERO);
        let (p, ..) = provider(r.clone(), Some(b"rt-1".to_vec()));
        assert_eq!(p.access_token(false).unwrap(), "at-1");
        assert_eq!(p.access_token(false).unwrap(), "at-1");
        assert_eq!(r.calls.load(Ordering::SeqCst), 1);
        assert_eq!(p.access_token(true).unwrap(), "at-2");
        assert_eq!(r.calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn invalid_grant_flags_reconnect_notifies_and_returns_auth_needed() {
        let r = Arc::new(Refresher {
            calls: AtomicUsize::new(0),
            delay: Duration::ZERO,
            result: Box::new(|_| Err(GoogleError::invalid_grant())),
        });
        let (p, store, notified) = provider(r, Some(b"rt-expired".to_vec()));
        let e = p.access_token(false).unwrap_err();
        assert!(e.is_auth_needed());
        assert_eq!(store.flagged.load(Ordering::SeqCst), 1);
        assert_eq!(notified.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn other_refresh_errors_pass_through_without_flagging() {
        let r = Arc::new(Refresher {
            calls: AtomicUsize::new(0),
            delay: Duration::ZERO,
            result: Box::new(|_| Err(GoogleError::http(500, "boom"))),
        });
        let (p, store, notified) = provider(r, Some(b"rt".to_vec()));
        let e = p.access_token(false).unwrap_err();
        assert!(e.is_transient());
        assert_eq!(store.flagged.load(Ordering::SeqCst), 0);
        assert_eq!(notified.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn missing_refresh_token_is_auth_needed() {
        let (p, store, _) = provider(ok_refresher(Duration::ZERO), None);
        assert!(p.access_token(false).unwrap_err().is_auth_needed());
        assert_eq!(store.flagged.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn undecryptable_blob_flags_reconnect() {
        let r = ok_refresher(Duration::ZERO);
        let (p, store, notified) = provider(r.clone(), Some(vec![0xff, 0xfe, 0xfd]));
        assert!(p.access_token(false).unwrap_err().is_auth_needed());
        assert_eq!(store.flagged.load(Ordering::SeqCst), 1);
        assert_eq!(notified.load(Ordering::SeqCst), 1);
        assert_eq!(r.calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn seed_primes_the_cache_so_no_refresh_happens() {
        let r = ok_refresher(Duration::ZERO);
        let (p, ..) = provider(r.clone(), Some(b"rt".to_vec()));
        p.seed("seeded-at", 3600);
        assert_eq!(p.access_token(false).unwrap(), "seeded-at");
        assert_eq!(r.calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_nearly_expired_token_is_refreshed() {
        let r = ok_refresher(Duration::ZERO);
        let (p, ..) = provider(r.clone(), Some(b"rt".to_vec()));
        p.seed("old", 30); // inside the 60 s margin
        assert_eq!(p.access_token(false).unwrap(), "at-1");
    }

    #[test]
    fn concurrent_callers_share_one_refresh() {
        let r = ok_refresher(Duration::from_millis(100));
        let (p, ..) = provider(r.clone(), Some(b"refresh".to_vec()));
        let p = Arc::new(p);
        let handles: Vec<_> = (0..3)
            .map(|_| {
                let p = p.clone();
                std::thread::spawn(move || p.access_token(false).unwrap())
            })
            .collect();
        let tokens: Vec<String> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert_eq!(tokens, vec!["at-1"; 3]);
        assert_eq!(r.calls.load(Ordering::SeqCst), 1);
    }
}
