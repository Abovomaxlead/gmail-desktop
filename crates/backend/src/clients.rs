//! Per-account Google client plumbing: one [`AccountTokenProvider`] per account,
//! shared by the Gmail client, the Gmail-settings client and the Drive / Calendar
//! / directory callers, so a single access-token cache backs all of them. The
//! three maps are keyed by the same account id and evicted together on remove or
//! reconnect: a cached provider still holds the pre-reconnect access token
//! (narrower-scoped, valid for up to an hour), so settings calls would keep
//! 403ing after a successful re-consent.

use std::collections::HashMap;
use std::sync::Arc;

use gn_core::types::{ConnectionState, StoreChangedEvent, StoreScope};
use gn_google::GoogleResult;
use gn_google::auth::{
    AccountTokenProvider, AuthFlowTokens, OAuthClient, RefreshTokenStore, TokenCipher, TokenRefresher, TokenResponse,
};
use gn_google::error::GoogleError;
use gn_google::gmail::client::{TokenSource, fetch_profile_email};
use gn_google::gmail::{GmailClient, GmailSettingsClient};
use gn_store::Store;
use parking_lot::Mutex;

/// The interactive parts of connecting an account: the browser consent flow and
/// the profile lookup that tells whose account it was.
pub trait AuthDriver: Send + Sync {
    /// Runs the consent flow; `login_hint` pre-selects the account (reconnect).
    fn run_flow(&self, login_hint: Option<&str>) -> GoogleResult<AuthFlowTokens>;
    /// The address the freshly minted access token belongs to.
    fn fetch_email(&self, access_token: &str) -> GoogleResult<String>;
}

/// Production [`AuthDriver`]: Google's loopback PKCE flow. When the OAuth client
/// file was not found every call fails with the descriptive load error.
pub struct GoogleAuth {
    oauth: Result<Arc<OAuthClient>, String>,
}

impl GoogleAuth {
    pub fn new(oauth: Result<Arc<OAuthClient>, String>) -> Self {
        Self { oauth }
    }
}

impl AuthDriver for GoogleAuth {
    fn run_flow(&self, login_hint: Option<&str>) -> GoogleResult<AuthFlowTokens> {
        match &self.oauth {
            Ok(client) => client.run_auth_flow(login_hint),
            Err(message) => Err(GoogleError::other(message.clone())),
        }
    }

    fn fetch_email(&self, access_token: &str) -> GoogleResult<String> {
        fetch_profile_email(access_token)
    }
}

/// Mints nothing: used when `oauth.client.json` is missing so token refreshes
/// fail with the reason instead of the app refusing to start.
pub(crate) struct MissingOAuth(pub String);

impl TokenRefresher for MissingOAuth {
    fn refresh_access_token(&self, _refresh_token: &str) -> GoogleResult<TokenResponse> {
        Err(GoogleError::other(self.0.clone()))
    }
}

/// The token provider's persistence, over the store.
pub(crate) struct StoreTokens(pub Arc<Store>);

impl RefreshTokenStore for StoreTokens {
    fn refresh_token_enc(&self, account_id: i64) -> Option<Vec<u8>> {
        self.0.get_refresh_token_enc(account_id).ok().flatten()
    }

    fn mark_reconnect_needed(&self, account_id: i64) {
        if let Err(e) = self.0.set_connection_state(account_id, ConnectionState::ReconnectNeeded) {
            log::warn!("[auth] cannot flag account {account_id} as needing reconnect: {e}");
        }
    }
}

pub(crate) type Broadcast = Arc<dyn Fn(StoreChangedEvent) + Send + Sync>;

pub(crate) struct Clients {
    store: Arc<Store>,
    refresher: Arc<dyn TokenRefresher>,
    cipher: Arc<dyn TokenCipher>,
    broadcast: Broadcast,
    gmail_base_url: Option<String>,
    providers: Mutex<HashMap<i64, Arc<AccountTokenProvider>>>,
    gmail: Mutex<HashMap<i64, Arc<GmailClient>>>,
    settings: Mutex<HashMap<i64, Arc<GmailSettingsClient>>>,
}

impl Clients {
    pub fn new(
        store: Arc<Store>,
        refresher: Arc<dyn TokenRefresher>,
        cipher: Arc<dyn TokenCipher>,
        broadcast: Broadcast,
        gmail_base_url: Option<String>,
    ) -> Self {
        Self {
            store,
            refresher,
            cipher,
            broadcast,
            gmail_base_url,
            providers: Mutex::default(),
            gmail: Mutex::default(),
            settings: Mutex::default(),
        }
    }

    pub fn provider(&self, account_id: i64) -> Arc<AccountTokenProvider> {
        self.providers
            .lock()
            .entry(account_id)
            .or_insert_with(|| {
                let broadcast = self.broadcast.clone();
                Arc::new(AccountTokenProvider::new(
                    account_id,
                    Arc::new(StoreTokens(self.store.clone())),
                    self.refresher.clone(),
                    self.cipher.clone(),
                    Arc::new(move || broadcast(StoreChangedEvent { scope: StoreScope::Accounts, account_id: None })),
                ))
            })
            .clone()
    }

    /// An access token for ad-hoc callers (directory search, avatars).
    pub fn access_token(&self, account_id: i64) -> GoogleResult<String> {
        self.provider(account_id).access_token(false)
    }

    fn with_base(&self, client: GmailClient) -> GmailClient {
        match &self.gmail_base_url {
            Some(url) => client.with_base_url(url.clone()),
            None => client,
        }
    }

    pub fn gmail(&self, account_id: i64) -> Arc<GmailClient> {
        self.gmail
            .lock()
            .entry(account_id)
            .or_insert_with(|| Arc::new(self.with_base(GmailClient::new(self.provider(account_id)))))
            .clone()
    }

    pub fn settings(&self, account_id: i64) -> Arc<GmailSettingsClient> {
        self.settings
            .lock()
            .entry(account_id)
            .or_insert_with(|| {
                Arc::new(GmailSettingsClient::from_client(self.with_base(GmailClient::new(self.provider(account_id)))))
            })
            .clone()
    }

    /// Drops every cached client/provider of the account; the next call rebuilds
    /// them and mints a token from whatever refresh token is stored by then.
    pub fn evict(&self, account_id: i64) {
        self.gmail.lock().remove(&account_id);
        self.settings.lock().remove(&account_id);
        self.providers.lock().remove(&account_id);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use gn_google::auth::PlaintextCipher;

    use super::*;

    struct CountingRefresher(AtomicUsize);

    impl TokenRefresher for CountingRefresher {
        fn refresh_access_token(&self, _rt: &str) -> GoogleResult<TokenResponse> {
            let n = self.0.fetch_add(1, Ordering::SeqCst) + 1;
            Ok(TokenResponse { access_token: format!("at-{n}"), refresh_token: None, expires_in: 3600 })
        }
    }

    fn clients() -> (Clients, Arc<CountingRefresher>, i64, Arc<Mutex<Vec<StoreChangedEvent>>>) {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let id = store.upsert_account("a@x.com", b"rt").unwrap().id;
        let refresher = Arc::new(CountingRefresher(AtomicUsize::new(0)));
        let events: Arc<Mutex<Vec<StoreChangedEvent>>> = Arc::default();
        let sink = events.clone();
        let c = Clients::new(
            store,
            refresher.clone(),
            Arc::new(PlaintextCipher),
            Arc::new(move |e| sink.lock().push(e)),
            None,
        );
        (c, refresher, id, events)
    }

    #[test]
    fn one_provider_backs_every_client_of_the_account() {
        let (c, refresher, id, _) = clients();
        assert!(Arc::ptr_eq(&c.provider(id), &c.provider(id)));
        assert!(Arc::ptr_eq(&c.gmail(id), &c.gmail(id)));
        assert!(Arc::ptr_eq(&c.settings(id), &c.settings(id)));
        assert_eq!(c.access_token(id).unwrap(), "at-1");
        assert_eq!(c.access_token(id).unwrap(), "at-1"); // cached
        assert_eq!(refresher.0.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn evicting_rebuilds_the_provider_so_a_fresh_token_is_minted() {
        let (c, _, id, _) = clients();
        let before = c.provider(id);
        assert_eq!(c.access_token(id).unwrap(), "at-1");
        c.evict(id);
        assert!(!Arc::ptr_eq(&before, &c.provider(id)));
        assert_eq!(c.access_token(id).unwrap(), "at-2");
    }

    #[test]
    fn an_undecryptable_token_flags_reconnect_and_tells_the_ui() {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let id = store.upsert_account("a@x.com", &[0xff, 0xfe]).unwrap().id; // not valid plaintext
        let events: Arc<Mutex<Vec<StoreChangedEvent>>> = Arc::default();
        let sink = events.clone();
        let c = Clients::new(
            store.clone(),
            Arc::new(CountingRefresher(AtomicUsize::new(0))),
            Arc::new(PlaintextCipher),
            Arc::new(move |e| sink.lock().push(e)),
            None,
        );
        assert!(c.access_token(id).unwrap_err().is_auth_needed());
        assert_eq!(store.get_account(id).unwrap().unwrap().connection_state, ConnectionState::ReconnectNeeded);
        assert_eq!(events.lock().as_slice(), [StoreChangedEvent { scope: StoreScope::Accounts, account_id: None }]);
    }

    #[test]
    fn a_missing_oauth_file_fails_token_refreshes_with_the_reason() {
        let err = MissingOAuth("Cannot read oauth.client.json".into()).refresh_access_token("rt").unwrap_err();
        assert!(err.message.contains("oauth.client.json"));
        let auth = GoogleAuth::new(Err("Cannot read oauth.client.json".into()));
        assert!(auth.run_flow(None).unwrap_err().message.contains("oauth.client.json"));
    }
}
