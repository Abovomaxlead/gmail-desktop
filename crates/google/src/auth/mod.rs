//! Google OAuth and token handling: PKCE, the consent flow and token endpoint,
//! client-config loading, token encryption at rest, the per-account access-token
//! provider and the targeted-reconnect decision logic.

pub mod client_config;
pub mod oauth;
pub mod pkce;
pub mod reconnect;
pub mod token_cipher;
pub mod token_provider;

pub use client_config::load_oauth_config;
pub use oauth::{
    AuthFlowTokens, GMAIL_SCOPES, OAuthClient, OAuthClientConfig, TokenRefresher, TokenResponse, gmail_scope,
};
pub use reconnect::{perform_reconnect, same_email};
pub use token_cipher::{PlaintextCipher, TokenCipher, default_cipher};
pub use token_provider::{AccountTokenProvider, RefreshTokenStore};
