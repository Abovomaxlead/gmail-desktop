//! PKCE (Proof Key for Code Exchange) helpers for the OAuth flow: generates a
//! random code verifier, derives its SHA-256 code challenge, and builds the
//! Google authorization URL used to launch interactive sign-in, optionally
//! pre-selecting an account via `login_hint` so a reconnect skips the chooser.

use sha2::{Digest, Sha256};

use crate::b64::encode_base64url;
use crate::http::query;

/// 32 random bytes as unpadded base64url (43 characters).
pub fn generate_verifier() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("OS random number generator unavailable");
    encode_base64url(&bytes)
}

pub fn challenge_from_verifier(verifier: &str) -> String {
    encode_base64url(&Sha256::digest(verifier.as_bytes()))
}

pub struct AuthUrlOptions<'a> {
    pub client_id: &'a str,
    pub redirect_uri: &'a str,
    pub challenge: &'a str,
    pub scope: &'a str,
    pub login_hint: Option<&'a str>,
}

pub fn build_auth_url(opts: &AuthUrlOptions<'_>) -> String {
    let mut pairs = vec![
        ("client_id", opts.client_id),
        ("redirect_uri", opts.redirect_uri),
        ("response_type", "code"),
        ("scope", opts.scope),
        ("code_challenge", opts.challenge),
        ("code_challenge_method", "S256"),
        ("access_type", "offline"),
        ("prompt", "consent"),
    ];
    // Pre-selects the account on Google's side so a reconnect lands on the right
    // one instead of the account chooser. Advisory only: the user can still pick
    // another account, which is why the reconnect handler verifies the result.
    if let Some(hint) = opts.login_hint.filter(|h| !h.is_empty()) {
        pairs.push(("login_hint", hint));
    }
    format!("https://accounts.google.com/o/oauth2/v2/auth?{}", query(pairs))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(url: &str) -> (String, std::collections::HashMap<String, String>) {
        let u = url::Url::parse(url).unwrap();
        let origin_path = format!("{}://{}{}", u.scheme(), u.host_str().unwrap(), u.path());
        (origin_path, u.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect())
    }

    #[test]
    fn verifier_is_43_plus_urlsafe_chars_and_random() {
        let v = generate_verifier();
        assert!(v.len() >= 43);
        assert!(v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        assert_ne!(generate_verifier(), v);
    }

    #[test]
    fn challenge_matches_rfc7636_appendix_b() {
        assert_eq!(
            challenge_from_verifier("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    fn opts(login_hint: Option<&'static str>) -> AuthUrlOptions<'static> {
        AuthUrlOptions {
            client_id: "cid-123",
            redirect_uri: "http://127.0.0.1:9999/callback",
            challenge: "chal",
            scope: "https://www.googleapis.com/auth/gmail.modify",
            login_hint,
        }
    }

    #[test]
    fn auth_url_contains_all_required_parameters() {
        let (base, p) = params(&build_auth_url(&opts(None)));
        assert_eq!(base, "https://accounts.google.com/o/oauth2/v2/auth");
        assert_eq!(p["client_id"], "cid-123");
        assert_eq!(p["redirect_uri"], "http://127.0.0.1:9999/callback");
        assert_eq!(p["response_type"], "code");
        assert_eq!(p["code_challenge"], "chal");
        assert_eq!(p["code_challenge_method"], "S256");
        assert_eq!(p["access_type"], "offline");
        assert_eq!(p["prompt"], "consent");
        assert_eq!(p["scope"], "https://www.googleapis.com/auth/gmail.modify");
        assert!(!p.contains_key("login_hint"));
    }

    #[test]
    fn auth_url_includes_login_hint_and_keeps_consent_prompt() {
        let (_, p) = params(&build_auth_url(&opts(Some("a@example.com"))));
        assert_eq!(p["login_hint"], "a@example.com");
        // prompt=consent is what makes Google mint a new refresh token.
        assert_eq!(p["prompt"], "consent");
    }
}
