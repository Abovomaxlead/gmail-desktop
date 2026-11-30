//! The typed error every Google client returns. Callers branch on `kind`:
//! reconnect the account (`AuthNeeded`), show the reconnect-for-scope banner
//! (`ScopeInsufficient`), queue the action for later (`Transport`), or surface
//! a real failure (`Api` / `Other`). Replaces the TS `GmailApiError`,
//! `DriveApiError`, `CalendarApiError`, `DirectoryApiError`, `AuthNeededError`
//! and `InvalidGrantError` classes.

use gn_core::scope::{SettingsOutcome, scope_insufficient};

/// Why a Google call failed, coarse enough for callers to pick a reaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// The account has no usable refresh token / Google revoked it: reconnect.
    AuthNeeded,
    /// The token endpoint answered `invalid_grant` (refresh token expired or revoked).
    /// The token provider converts this to `AuthNeeded`.
    InvalidGrant,
    /// 403 carrying an insufficient-scope marker: the user must reconnect to grant it.
    ScopeInsufficient,
    /// No HTTP answer (offline, DNS, timeout, connection reset) or Google being
    /// busy (429 / 5xx). Replayable later: the offline action queue keys on this.
    Transport,
    /// Google answered with a non-retryable HTTP error (4xx, a genuine 403, ...).
    Api,
    /// Local failure: bad config, unparseable response, cancelled OAuth flow, ...
    Other,
}

#[derive(Debug, Clone, thiserror::Error)]
#[error("{message}")]
pub struct GoogleError {
    /// HTTP status when Google (or the token endpoint) answered.
    pub status: Option<u16>,
    pub message: String,
    pub kind: ErrorKind,
}

pub type GoogleResult<T> = Result<T, GoogleError>;

impl GoogleError {
    /// An HTTP failure, classified by status and message: 429/5xx are transport
    /// (Google busy, as replayable as being offline); a 403 with an
    /// insufficient-scope marker is a scope gap; everything else is an API error.
    pub fn http(status: u16, message: impl Into<String>) -> Self {
        let message = message.into();
        let kind = if status == 429 || status >= 500 {
            ErrorKind::Transport
        } else if scope_insufficient(Some(status), &message) {
            ErrorKind::ScopeInsufficient
        } else {
            ErrorKind::Api
        };
        Self { status: Some(status), message, kind }
    }

    /// The request never got an HTTP answer (connection, DNS, TLS, timeout).
    pub fn network(message: impl Into<String>) -> Self {
        Self { status: None, message: message.into(), kind: ErrorKind::Transport }
    }

    pub fn auth_needed(message: impl Into<String>) -> Self {
        Self { status: None, message: message.into(), kind: ErrorKind::AuthNeeded }
    }

    pub fn invalid_grant() -> Self {
        Self {
            status: Some(400),
            message: "refresh token expired or revoked".into(),
            kind: ErrorKind::InvalidGrant,
        }
    }

    pub fn other(message: impl Into<String>) -> Self {
        Self { status: None, message: message.into(), kind: ErrorKind::Other }
    }

    pub fn is_auth_needed(&self) -> bool {
        self.kind == ErrorKind::AuthNeeded
    }

    pub fn is_scope_insufficient(&self) -> bool {
        self.kind == ErrorKind::ScopeInsufficient
    }

    /// Offline, 429 or 5xx: the failure says nothing about the request itself,
    /// so a queued replay may succeed (the Rust `isTransientFailure`).
    pub fn is_transient(&self) -> bool {
        self.kind == ErrorKind::Transport
    }
}

/// Turn a Drive / Calendar / settings result into the typed outcome the UI
/// contract uses: a scope gap becomes `SettingsOutcome::ScopeError` instead of
/// an error, every other failure stays an error.
pub fn scope_outcome<T>(result: GoogleResult<T>) -> GoogleResult<SettingsOutcome<T>> {
    match result {
        Ok(v) => Ok(SettingsOutcome::Value(v)),
        Err(e) if e.is_scope_insufficient() => Ok(SettingsOutcome::ScopeError),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_http_failures() {
        assert_eq!(GoogleError::http(429, "slow down").kind, ErrorKind::Transport);
        assert_eq!(GoogleError::http(503, "busy").kind, ErrorKind::Transport);
        assert_eq!(GoogleError::http(404, "nope").kind, ErrorKind::Api);
        assert_eq!(GoogleError::http(403, "forbidden").kind, ErrorKind::Api);
        assert_eq!(
            GoogleError::http(403, r#"{"reason":"insufficientPermissions"}"#).kind,
            ErrorKind::ScopeInsufficient
        );
        assert!(GoogleError::network("dns").is_transient());
        assert!(!GoogleError::auth_needed("x").is_transient());
    }

    #[test]
    fn scope_outcome_maps_only_scope_gaps() {
        let scope = GoogleError::http(403, "ACCESS_TOKEN_SCOPE_INSUFFICIENT");
        assert_eq!(scope_outcome::<u8>(Err(scope)).unwrap(), SettingsOutcome::ScopeError);
        assert!(scope_outcome::<u8>(Err(GoogleError::http(500, "x"))).is_err());
        assert_eq!(scope_outcome(Ok(3)).unwrap(), SettingsOutcome::Value(3));
    }
}
