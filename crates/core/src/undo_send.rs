//! Undo-send targeting logic for the outbox. Determines which pending outbox
//! entry, if any, the "undo send" shortcut (z / Ctrl+Z) would currently cancel.

use crate::types::{OutboxRow, OutboxState};

/// The outbox row an "undo send" would cancel: the most recent (highest id)
/// entry still pending inside its undo window. `None` when nothing is
/// cancellable — the binding's guard keeps the key unclaimed then.
pub fn undo_target(outbox: &[OutboxRow], now: i64) -> Option<&OutboxRow> {
    outbox
        .iter()
        .filter(|o| o.state == OutboxState::Pending && o.next_attempt_at > now)
        .max_by_key(|o| o.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ComposePayload;

    fn row(id: i64, state: OutboxState, next_attempt_at: i64) -> OutboxRow {
        OutboxRow {
            id,
            account_id: 1,
            payload: ComposePayload::default(),
            state,
            attempts: 0,
            next_attempt_at,
            last_error: None,
        }
    }

    #[test]
    fn picks_the_most_recent_pending_row_inside_its_window() {
        let a = [row(1, OutboxState::Pending, 5_000), row(2, OutboxState::Pending, 6_000)];
        assert_eq!(undo_target(&a, 1_000).map(|r| r.id), Some(2));
        let b = [row(2, OutboxState::Pending, 6_000), row(1, OutboxState::Pending, 5_000)];
        assert_eq!(undo_target(&b, 1_000).map(|r| r.id), Some(2));
    }

    #[test]
    fn ignores_expired_windows_and_non_pending_states() {
        let rows = [
            row(1, OutboxState::Pending, 900),
            row(2, OutboxState::Sending, 5_000),
            row(3, OutboxState::Failed, 5_000),
            row(4, OutboxState::Sent, 5_000),
        ];
        assert!(undo_target(&rows, 1_000).is_none());
    }

    #[test]
    fn a_row_firing_exactly_now_is_no_longer_cancellable() {
        assert!(undo_target(&[row(1, OutboxState::Pending, 1_000)], 1_000).is_none());
    }

    #[test]
    fn empty_outbox_has_no_target() {
        assert!(undo_target(&[], 1_000).is_none());
    }
}
