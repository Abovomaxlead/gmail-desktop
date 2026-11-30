//! SQLite persistence for the pending-actions queue: thread mutations that were
//! applied locally but could not reach Gmail because the machine was offline.
//! Mirrors the outbox's shape (enqueue, claim due rows, retry with backoff,
//! drop) so a queued archive survives an app restart and replays when the
//! network returns.

use rusqlite::{OptionalExtension, Row, params};

use crate::{Result, Store, parse_string_list};

/// A queued mutation. `Modify` carries the label delta (archive, star, read,
/// spam, mute, important, move, label edits all reduce to one); `Trash` is
/// Gmail's dedicated endpoint and carries no labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingKind {
    Modify,
    Trash,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingAction {
    pub id: i64,
    pub account_id: i64,
    pub thread_id: String,
    pub kind: PendingKind,
    pub add: Vec<String>,
    pub remove: Vec<String>,
    pub attempts: u32,
    pub next_attempt_at: i64,
    pub last_error: Option<String>,
}

fn to_action(r: &Row<'_>) -> rusqlite::Result<PendingAction> {
    let kind: String = r.get("kind")?;
    Ok(PendingAction {
        id: r.get("id")?,
        account_id: r.get("account_id")?,
        thread_id: r.get("thread_id")?,
        kind: if kind == "trash" { PendingKind::Trash } else { PendingKind::Modify },
        add: parse_string_list(&r.get::<_, String>("add_labels")?),
        remove: parse_string_list(&r.get::<_, String>("remove_labels")?),
        attempts: r.get::<_, i64>("attempts")? as u32,
        next_attempt_at: r.get("next_attempt_at")?,
        last_error: r.get("last_error")?,
    })
}

/// Exponential backoff capped at 5 minutes, so a long offline stretch does not
/// spin the queue while still recovering quickly once the network is back.
pub fn backoff_ms(attempts: u32) -> i64 {
    let exp = attempts.saturating_sub(1).min(20);
    (2_000i64 << exp).min(5 * 60_000)
}

impl Store {
    pub fn enqueue_action(
        &self,
        account_id: i64,
        thread_id: &str,
        kind: PendingKind,
        add: &[String],
        remove: &[String],
        now: i64,
    ) -> Result<i64> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO pending_actions (account_id, thread_id, kind, add_labels, remove_labels, created_at, next_attempt_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![
                account_id,
                thread_id,
                match kind {
                    PendingKind::Modify => "modify",
                    PendingKind::Trash => "trash",
                },
                serde_json::to_string(add)?,
                serde_json::to_string(remove)?,
                now,
                now
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Queued actions for an account that are due to be retried, oldest first.
    /// Order matters: two mutations on the same thread must replay in the order
    /// the user made them, or an "archive then star" ends up as "star then archive".
    pub fn claim_due_actions(&self, account_id: i64, now: i64) -> Result<Vec<PendingAction>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT * FROM pending_actions
             WHERE account_id = ? AND next_attempt_at <= ?
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![account_id, now], to_action)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn count_pending_actions(&self, account_id: i64) -> Result<u32> {
        let n: i64 = self
            .conn
            .lock()
            .query_row("SELECT COUNT(*) FROM pending_actions WHERE account_id = ?", [account_id], |r| r.get(0))?;
        Ok(n as u32)
    }

    pub fn delete_action(&self, id: i64) -> Result<()> {
        self.conn.lock().execute("DELETE FROM pending_actions WHERE id = ?", [id])?;
        Ok(())
    }

    /// Records a failed replay: counts the attempt and schedules the next one
    /// with [`backoff_ms`].
    pub fn fail_action(&self, id: i64, error: &str, now: i64) -> Result<()> {
        let conn = self.conn.lock();
        let attempts: Option<i64> =
            conn.query_row("SELECT attempts FROM pending_actions WHERE id = ?", [id], |r| r.get(0)).optional()?;
        let Some(attempts) = attempts else { return Ok(()) };
        let attempts = attempts as u32 + 1;
        conn.execute(
            "UPDATE pending_actions SET attempts = ?, next_attempt_at = ?, last_error = ? WHERE id = ?",
            params![attempts, now + backoff_ms(attempts), error, id],
        )?;
        Ok(())
    }

    /// Dropped with the account so a re-added address never replays the old
    /// one's mutations against it. (`pending_actions` has no foreign key.)
    pub fn clear_actions_for_account(&self, account_id: i64) -> Result<()> {
        self.conn.lock().execute("DELETE FROM pending_actions WHERE account_id = ?", [account_id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{PendingKind, backoff_ms};
    use crate::testutil::store_with_account;

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn backoff_doubles_from_two_seconds_and_caps_at_five_minutes() {
        assert_eq!(backoff_ms(0), 2_000);
        assert_eq!(backoff_ms(1), 2_000);
        assert_eq!(backoff_ms(2), 4_000);
        assert_eq!(backoff_ms(3), 8_000);
        assert_eq!(backoff_ms(8), 256_000);
        assert_eq!(backoff_ms(9), 300_000);
        assert_eq!(backoff_ms(400), 300_000);
    }

    #[test]
    fn enqueue_then_claim_returns_actions_in_the_order_they_were_made() {
        let (s, a) = store_with_account();
        let first = s.enqueue_action(a, "t1", PendingKind::Modify, &[], &strs(&["INBOX"]), 1000).unwrap();
        let second = s.enqueue_action(a, "t1", PendingKind::Modify, &strs(&["STARRED"]), &[], 1000).unwrap();
        let third = s.enqueue_action(a, "t2", PendingKind::Trash, &[], &[], 1000).unwrap();
        let due = s.claim_due_actions(a, 1000).unwrap();
        assert_eq!(due.iter().map(|d| d.id).collect::<Vec<_>>(), [first, second, third]);
        assert_eq!(due[0].remove, ["INBOX"]);
        assert_eq!(due[1].add, ["STARRED"]);
        assert_eq!(due[2].kind, PendingKind::Trash);
        assert_eq!(s.count_pending_actions(a).unwrap(), 3);
    }

    #[test]
    fn fail_action_counts_the_attempt_backs_off_and_hides_the_row_until_due() {
        let (s, a) = store_with_account();
        let id = s.enqueue_action(a, "t1", PendingKind::Modify, &[], &strs(&["INBOX"]), 1000).unwrap();
        s.fail_action(id, "offline", 5000).unwrap();
        assert!(s.claim_due_actions(a, 5000).unwrap().is_empty());
        let due = s.claim_due_actions(a, 5000 + 2_000).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!((due[0].attempts, due[0].last_error.as_deref()), (1, Some("offline")));
        s.fail_action(id, "offline", 10_000).unwrap();
        assert_eq!(s.claim_due_actions(a, 20_000).unwrap()[0].next_attempt_at, 14_000);
        s.fail_action(9999, "ghost", 0).unwrap(); // unknown id: no-op
    }

    #[test]
    fn delete_and_clear_drop_rows_per_account() {
        let (s, a) = store_with_account();
        let b = s.upsert_account("b@example.com", b"rt").unwrap().id;
        let id = s.enqueue_action(a, "t1", PendingKind::Trash, &[], &[], 1).unwrap();
        s.enqueue_action(a, "t2", PendingKind::Trash, &[], &[], 1).unwrap();
        s.enqueue_action(b, "t3", PendingKind::Trash, &[], &[], 1).unwrap();
        s.delete_action(id).unwrap();
        assert_eq!(s.count_pending_actions(a).unwrap(), 1);
        s.clear_actions_for_account(a).unwrap();
        assert_eq!(s.count_pending_actions(a).unwrap(), 0);
        assert_eq!(s.count_pending_actions(b).unwrap(), 1);
    }

    #[test]
    fn unreadable_label_json_reads_as_an_empty_delta() {
        let (s, a) = store_with_account();
        s.with_conn(|c| {
            c.execute(
                "INSERT INTO pending_actions (account_id, thread_id, kind, add_labels, remove_labels, created_at)
                 VALUES (?, 't1', 'weird', 'nope', '[1,\"X\"]', 0)",
                [a],
            )
            .unwrap();
        });
        let due = s.claim_due_actions(a, 0).unwrap();
        assert_eq!((due[0].kind, due[0].add.clone(), due[0].remove.clone()), (PendingKind::Modify, vec![], strs(&["X"])));
    }
}
