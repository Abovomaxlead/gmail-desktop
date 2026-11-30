//! Per-account Gmail settings-scope state and the typed outcome settings
//! operations return instead of failing: the value, a scope gap the user fixes
//! by reconnecting, or "not applicable to this account".

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SettingsScopeState {
    Ok,
    Insufficient,
    #[default]
    Unknown,
}

/// Result of a server-backed settings call (Gmail settings, Drive, Calendar).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsOutcome<T> {
    Value(T),
    /// The account's token lacks the required scope: show the reconnect banner.
    ScopeError,
    /// The API surfaces the setting but it cannot apply to this account.
    Unavailable,
}

impl<T> SettingsOutcome<T> {
    pub fn value(self) -> Option<T> {
        match self {
            Self::Value(v) => Some(v),
            _ => None,
        }
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> SettingsOutcome<U> {
        match self {
            Self::Value(v) => SettingsOutcome::Value(f(v)),
            Self::ScopeError => SettingsOutcome::ScopeError,
            Self::Unavailable => SettingsOutcome::Unavailable,
        }
    }
}

/// True only for a 403 that carries an insufficient-scope marker; any other
/// 403 is a genuine permission denial, not a reconnect-fixable gap.
pub fn scope_insufficient(status: Option<u16>, message: &str) -> bool {
    let has_403 = status == Some(403) || message.split(|c: char| !c.is_ascii_digit()).any(|t| t == "403");
    let marker = message.contains("insufficientPermissions") || message.contains("ACCESS_TOKEN_SCOPE_INSUFFICIENT");
    has_403 && marker
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_insufficient_needs_both_403_and_marker() {
        assert!(scope_insufficient(Some(403), "reason: insufficientPermissions"));
        assert!(scope_insufficient(None, "HTTP 403: ACCESS_TOKEN_SCOPE_INSUFFICIENT"));
        assert!(!scope_insufficient(Some(403), "forbidden"));
        assert!(!scope_insufficient(Some(401), "insufficientPermissions"));
        assert!(!scope_insufficient(None, "code 4031 insufficientPermissions"));
    }
}
