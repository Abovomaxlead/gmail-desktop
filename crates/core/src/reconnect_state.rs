//! Derives the reconnect UI's state from the account list: which accounts
//! Google has disconnected, and whether the blocking modal should open. The
//! modal is shown once per account per app run — "Later" records the currently
//! broken accounts, so it reappears only when a different account drops out.

use std::collections::HashSet;

use crate::translate::Translate;
use crate::types::{AccountRow, ConnectionState, ReconnectResult};

/// Localised message for a failed reconnect, or `None` when it succeeded.
/// Shared by the dialog (inline, per row) and the bar/account-switcher path
/// (toast) so both word the same failure identically.
pub fn reconnect_error_message(result: &ReconnectResult, t: Translate) -> Option<String> {
    match result {
        ReconnectResult::Ok { .. } => None,
        ReconnectResult::WrongAccount { expected, actual } => {
            Some(t("reconnect.wrongAccount", &[("actual", actual), ("expected", expected)]))
        }
        ReconnectResult::UnknownAccount => Some(t("reconnect.unknownAccount", &[])),
        // `message` is Google's / the flow's own wording — interpolated, not translated.
        ReconnectResult::Failed { message } => Some(t("reconnect.failed", &[("error", message)])),
    }
}

pub fn disconnected_accounts(accounts: &[AccountRow]) -> Vec<&AccountRow> {
    accounts.iter().filter(|a| a.connection_state == ConnectionState::ReconnectNeeded).collect()
}

pub fn unprompted_disconnected<'a>(accounts: &'a [AccountRow], prompted_ids: &HashSet<i64>) -> Vec<&'a AccountRow> {
    disconnected_accounts(accounts).into_iter().filter(|a| !prompted_ids.contains(&a.id)).collect()
}

pub fn should_prompt_reconnect(accounts: &[AccountRow], prompted_ids: &HashSet<i64>) -> bool {
    !unprompted_disconnected(accounts, prompted_ids).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::test_en::t;

    fn acct(id: i64, state: ConnectionState) -> AccountRow {
        AccountRow {
            id,
            email: format!("a{id}@example.com"),
            connection_state: state,
            notifications_muted: false,
            color: None,
            badge_enabled: true,
            notify_sound: Default::default(),
        }
    }

    fn connected(id: i64) -> AccountRow {
        acct(id, ConnectionState::Connected)
    }
    fn broken(id: i64) -> AccountRow {
        acct(id, ConnectionState::ReconnectNeeded)
    }
    fn ids(v: Vec<&AccountRow>) -> Vec<i64> {
        v.into_iter().map(|a| a.id).collect()
    }
    fn set(ids: &[i64]) -> HashSet<i64> {
        ids.iter().copied().collect()
    }

    #[test]
    fn disconnected_accounts_keeps_only_reconnect_needed_in_order() {
        assert_eq!(ids(disconnected_accounts(&[connected(1), broken(2), connected(3), broken(4)])), [2, 4]);
        assert!(disconnected_accounts(&[connected(1), connected(2)]).is_empty());
        assert!(disconnected_accounts(&[]).is_empty());
    }

    #[test]
    fn prompt_is_false_when_nothing_is_disconnected() {
        assert!(!should_prompt_reconnect(&[connected(1), connected(2)], &set(&[])));
        assert!(!should_prompt_reconnect(&[], &set(&[])));
    }

    #[test]
    fn prompt_is_true_for_a_disconnected_account_not_yet_prompted() {
        assert!(should_prompt_reconnect(&[connected(1), broken(2)], &set(&[])));
    }

    #[test]
    fn prompt_is_false_once_every_disconnected_account_was_prompted() {
        assert!(!should_prompt_reconnect(&[broken(2), broken(3)], &set(&[2, 3])));
    }

    #[test]
    fn prompt_returns_when_a_new_account_disconnects_after_later() {
        assert!(should_prompt_reconnect(&[broken(2), broken(3)], &set(&[2])));
    }

    #[test]
    fn a_prompted_account_that_reconnected_does_not_keep_the_prompt_open() {
        assert!(!should_prompt_reconnect(&[connected(2)], &set(&[2])));
    }

    #[test]
    fn unprompted_disconnected_lists_exactly_what_still_needs_a_prompt() {
        assert_eq!(ids(unprompted_disconnected(&[connected(1), broken(2), broken(3)], &set(&[2]))), [3]);
    }

    #[test]
    fn error_messages() {
        assert_eq!(reconnect_error_message(&ReconnectResult::Ok { email: "a@example.com".into() }, &t), None);
        assert_eq!(
            reconnect_error_message(
                &ReconnectResult::WrongAccount { expected: "a@example.com".into(), actual: "other@example.com".into() },
                &t
            )
            .as_deref(),
            Some("You signed in as other@example.com, but a@example.com is the account that needs reconnecting. Nothing was changed.")
        );
        assert_eq!(
            reconnect_error_message(&ReconnectResult::UnknownAccount, &t).as_deref(),
            Some("That account is no longer on this device. Nothing was changed.")
        );
        assert_eq!(
            reconnect_error_message(&ReconnectResult::Failed { message: "invalid_grant".into() }, &t).as_deref(),
            Some("Reconnecting failed: invalid_grant")
        );
    }
}
