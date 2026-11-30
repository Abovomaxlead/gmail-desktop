//! Drag-and-drop target resolution for cross-account thread copying: which
//! connected accounts a dragged thread can be dropped onto.

use crate::types::AccountRow;

/// Accounts a dragged thread may be copied *to*: every account except the
/// active one (the drag source is always the active account's list). Order is
/// preserved so the drop bar mirrors the switcher menu ordering.
pub fn drop_targets(accounts: &[AccountRow], active_account_id: Option<i64>) -> Vec<&AccountRow> {
    accounts.iter().filter(|a| Some(a.id) != active_account_id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ConnectionState;

    fn acct(id: i64) -> AccountRow {
        AccountRow {
            id,
            email: format!("{id}@x.com"),
            connection_state: ConnectionState::Connected,
            notifications_muted: false,
            color: None,
            badge_enabled: true,
            notify_sound: Default::default(),
        }
    }

    fn ids(v: Vec<&AccountRow>) -> Vec<i64> {
        v.into_iter().map(|a| a.id).collect()
    }

    #[test]
    fn excludes_the_active_account_and_preserves_order() {
        let all = [acct(1), acct(2), acct(3)];
        assert_eq!(ids(drop_targets(&all, Some(1))), [2, 3]);
        assert_eq!(ids(drop_targets(&all, Some(2))), [1, 3]);
    }

    #[test]
    fn edge_cases() {
        assert!(drop_targets(&[acct(1)], Some(1)).is_empty());
        assert_eq!(ids(drop_targets(&[acct(1), acct(2)], Some(99))), [1, 2]);
        assert_eq!(ids(drop_targets(&[acct(1)], None)), [1]);
        assert!(drop_targets(&[], Some(1)).is_empty());
    }
}
