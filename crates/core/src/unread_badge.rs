//! Unread-count badge helpers. Aggregates per-account unread counts into a
//! single total (respecting each account's `badge_enabled` opt-out) and formats
//! that total into a capped badge string, shared by the in-app account-switcher
//! badge and the OS taskbar overlay.

use std::collections::HashMap;

use crate::types::AccountRow;

/// Aggregates per-account unread counts into the header's single aggregate
/// badge number, excluding accounts that opted out via `badge_enabled == false`.
/// This does NOT affect the per-account numbers shown in the account-switcher
/// menu — those read `counts[a.id]` directly and stay visible regardless.
pub fn aggregate_unread_badge(accounts: &[AccountRow], counts: &HashMap<i64, u32>) -> u32 {
    accounts
        .iter()
        .filter(|a| a.badge_enabled)
        .map(|a| counts.get(&a.id).copied().unwrap_or(0))
        .sum()
}

/// Formats an unread total for a badge: empty when zero (badge hidden), the
/// number up to 99, and `99+` above that.
pub fn badge_text(count: u32) -> String {
    match count {
        0 => String::new(),
        1..=99 => count.to_string(),
        _ => "99+".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ConnectionState;

    fn acct(id: i64, badge_enabled: bool) -> AccountRow {
        AccountRow {
            id,
            email: format!("a{id}@x.com"),
            connection_state: ConnectionState::Connected,
            notifications_muted: false,
            color: None,
            badge_enabled,
            notify_sound: Default::default(),
        }
    }

    fn counts(pairs: &[(i64, u32)]) -> HashMap<i64, u32> {
        pairs.iter().copied().collect()
    }

    #[test]
    fn sums_across_badge_enabled_accounts() {
        assert_eq!(aggregate_unread_badge(&[acct(1, true), acct(2, true)], &counts(&[(1, 3), (2, 5)])), 8);
    }

    #[test]
    fn excludes_badge_disabled_accounts() {
        assert_eq!(aggregate_unread_badge(&[acct(1, true), acct(2, false)], &counts(&[(1, 3), (2, 5)])), 3);
        assert_eq!(aggregate_unread_badge(&[acct(1, false), acct(2, false)], &counts(&[(1, 3), (2, 5)])), 0);
    }

    #[test]
    fn missing_counts_default_to_zero() {
        assert_eq!(aggregate_unread_badge(&[acct(1, true)], &counts(&[])), 0);
    }

    #[test]
    fn badge_text_caps_at_99_plus_and_hides_zero() {
        assert_eq!(badge_text(0), "");
        assert_eq!(badge_text(7), "7");
        assert_eq!(badge_text(99), "99");
        assert_eq!(badge_text(100), "99+");
        assert_eq!(badge_text(4213), "99+");
    }
}
