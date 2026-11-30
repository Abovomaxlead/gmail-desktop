//! Targeted account reconnect: re-runs the OAuth consent flow with the broken
//! account's address as `login_hint`, then verifies that the account Google
//! actually signed in as is the one that needed reconnecting. On a mismatch it
//! persists nothing: otherwise picking the wrong account in Google's chooser
//! would silently add a second account and leave the broken one broken. Every
//! side effect is injected so the decision logic is testable without a browser.

use gn_core::ReconnectResult;

use super::oauth::AuthFlowTokens;
use crate::error::GoogleResult;

pub fn same_email(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// - `run_flow(login_hint)`: the consent flow (`OAuthClient::run_auth_flow`).
/// - `fetch_email(access_token)`: the signed-in address (`fetch_profile_email`).
/// - `persist(email, refresh_token)`: only called on a verified match.
pub fn perform_reconnect(
    expected_email: &str,
    run_flow: impl FnOnce(&str) -> GoogleResult<AuthFlowTokens>,
    fetch_email: impl FnOnce(&str) -> GoogleResult<String>,
    persist: impl FnOnce(&str, &str),
) -> ReconnectResult {
    // A failed flow covers the user closing the browser tab, the 5-minute
    // loopback timeout, and Google returning an error: all leave the store untouched.
    let tokens = match run_flow(expected_email) {
        Ok(t) => t,
        Err(e) => return ReconnectResult::Failed { message: e.to_string() },
    };
    let actual = match fetch_email(&tokens.access_token) {
        Ok(a) => a,
        Err(e) => return ReconnectResult::Failed { message: e.to_string() },
    };
    if !same_email(&actual, expected_email) {
        return ReconnectResult::WrongAccount { expected: expected_email.to_owned(), actual };
    }
    persist(&actual, &tokens.refresh_token);
    ReconnectResult::Ok { email: actual }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;
    use crate::error::GoogleError;

    fn tokens() -> GoogleResult<AuthFlowTokens> {
        Ok(AuthFlowTokens { refresh_token: "rt-new".into(), access_token: "at-1".into(), expires_in: 3600 })
    }

    #[test]
    fn same_email_ignores_case_and_whitespace() {
        assert!(same_email("A@Example.com", "a@example.com"));
        assert!(same_email(" a@example.com ", "a@example.com"));
        assert!(!same_email("a@example.com", "b@example.com"));
    }

    #[test]
    fn matching_email_persists_and_reports_ok() {
        let persisted = RefCell::new(Vec::new());
        let r = perform_reconnect(
            "a@example.com",
            |_| tokens(),
            |at| {
                assert_eq!(at, "at-1");
                Ok("a@example.com".into())
            },
            |e, rt| persisted.borrow_mut().push((e.to_owned(), rt.to_owned())),
        );
        assert_eq!(r, ReconnectResult::Ok { email: "a@example.com".into() });
        assert_eq!(*persisted.borrow(), vec![("a@example.com".to_owned(), "rt-new".to_owned())]);
    }

    #[test]
    fn login_hint_is_the_expected_email() {
        let hint = RefCell::new(String::new());
        perform_reconnect(
            "a@example.com",
            |h| {
                *hint.borrow_mut() = h.to_owned();
                tokens()
            },
            |_| Ok("a@example.com".into()),
            |_, _| {},
        );
        assert_eq!(*hint.borrow(), "a@example.com");
    }

    #[test]
    fn case_different_email_still_matches() {
        let persisted = Cell::new(0);
        let r = perform_reconnect("a@example.com", |_| tokens(), |_| Ok("A@Example.COM".into()), |_, _| {
            persisted.set(persisted.get() + 1)
        });
        assert!(matches!(r, ReconnectResult::Ok { .. }));
        assert_eq!(persisted.get(), 1);
    }

    #[test]
    fn different_email_is_wrong_account_and_persists_nothing() {
        let persisted = Cell::new(0);
        let r = perform_reconnect("a@example.com", |_| tokens(), |_| Ok("other@example.com".into()), |_, _| {
            persisted.set(persisted.get() + 1)
        });
        assert_eq!(
            r,
            ReconnectResult::WrongAccount { expected: "a@example.com".into(), actual: "other@example.com".into() }
        );
        assert_eq!(persisted.get(), 0);
    }

    #[test]
    fn failed_flow_reports_failed_and_persists_nothing() {
        let persisted = Cell::new(0);
        let r = perform_reconnect(
            "a@example.com",
            |_| Err(GoogleError::other("OAuth flow timed out after 5 minutes")),
            |_| Ok("a@example.com".into()),
            |_, _| persisted.set(persisted.get() + 1),
        );
        let ReconnectResult::Failed { message } = r else { panic!("expected failed") };
        assert!(message.contains("timed out"));
        assert_eq!(persisted.get(), 0);
    }

    #[test]
    fn failed_profile_lookup_reports_failed_and_persists_nothing() {
        let persisted = Cell::new(0);
        let r = perform_reconnect(
            "a@example.com",
            |_| tokens(),
            |_| Err(GoogleError::http(500, "profile fetch failed: 500")),
            |_, _| persisted.set(persisted.get() + 1),
        );
        assert!(matches!(r, ReconnectResult::Failed { .. }));
        assert_eq!(persisted.get(), 0);
    }
}
