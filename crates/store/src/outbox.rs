//! SQLite persistence and queue logic for the local send outbox (the `outbox`
//! table), backing the undo-send/offline-send flow: enqueue, cancel-while-
//! pending, claim-next-for-sending with attempt tracking, mark sent/failed with
//! exponential backoff, recover items stuck 'sending' after a crash, and list
//! an account's non-sent outbox items.

use gn_core::types::{ComposePayload, OutboxRow, OutboxState};
use rusqlite::{OptionalExtension, Row, params};

use crate::settings::get_settings_on;
use crate::{Result, Store};

pub const MAX_ATTEMPTS: u32 = 5;
pub const BACKOFF_BASE_MS: i64 = 30_000;

const COLS: &str = "id, account_id, payload, state, attempts, next_attempt_at, last_error";

fn state_of(s: &str) -> OutboxState {
    match s {
        "sending" => OutboxState::Sending,
        "sent" => OutboxState::Sent,
        "failed" => OutboxState::Failed,
        _ => OutboxState::Pending,
    }
}

/// A raw row whose payload is still JSON; parsed outside the rusqlite callback
/// so a corrupt payload surfaces as an error of our own.
struct Raw {
    id: i64,
    account_id: i64,
    payload: String,
    state: String,
    attempts: i64,
    next_attempt_at: i64,
    last_error: Option<String>,
}

fn raw(r: &Row<'_>) -> rusqlite::Result<Raw> {
    Ok(Raw {
        id: r.get(0)?,
        account_id: r.get(1)?,
        payload: r.get(2)?,
        state: r.get(3)?,
        attempts: r.get(4)?,
        next_attempt_at: r.get(5)?,
        last_error: r.get(6)?,
    })
}

fn to_row(r: Raw) -> Result<OutboxRow> {
    Ok(OutboxRow {
        id: r.id,
        account_id: r.account_id,
        payload: serde_json::from_str(&r.payload)?,
        state: state_of(&r.state),
        attempts: r.attempts as u32,
        next_attempt_at: r.next_attempt_at,
        last_error: r.last_error,
    })
}

impl Store {
    /// The undo-send hold applied to a freshly-enqueued message, read FRESH from
    /// the settings store so a changed "Undo send window" takes effect on the
    /// very next send.
    pub fn undo_window_ms(&self) -> Result<i64> {
        Ok(i64::from(get_settings_on(&self.conn.lock())?.undo_send_seconds.value()) * 1000)
    }

    /// Queues a message; with `delay_ms > 0` it stays invisible to
    /// [`Store::claim_next`] until `now + delay_ms`.
    pub fn enqueue(&self, account_id: i64, payload: &ComposePayload, delay_ms: i64, now: i64) -> Result<i64> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO outbox (account_id, payload, state, next_attempt_at) VALUES (?, ?, 'pending', ?)",
            params![account_id, serde_json::to_string(payload)?, if delay_ms > 0 { now + delay_ms } else { 0 }],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Undo send: removes a still-pending item and returns its payload. `None`
    /// once it has been claimed (or is already gone).
    pub fn cancel_pending(&self, id: i64) -> Result<Option<ComposePayload>> {
        let payload: Option<String> = self
            .conn
            .lock()
            .query_row("DELETE FROM outbox WHERE id = ? AND state = 'pending' RETURNING payload", [id], |r| r.get(0))
            .optional()?;
        Ok(payload.map(|p| serde_json::from_str(&p)).transpose()?)
    }

    pub fn discard_outbox_item(&self, id: i64) -> Result<()> {
        self.conn.lock().execute("DELETE FROM outbox WHERE id = ? AND state = 'failed'", [id])?;
        Ok(())
    }

    /// Takes the oldest due pending item of the account, marking it `sending`
    /// and counting the attempt.
    pub fn claim_next(&self, account_id: i64, now: i64) -> Result<Option<OutboxRow>> {
        let r = self
            .conn
            .lock()
            .query_row(
                &format!(
                    "UPDATE outbox SET state = 'sending', attempts = attempts + 1
                     WHERE id = (
                       SELECT id FROM outbox
                       WHERE account_id = ? AND state = 'pending' AND next_attempt_at <= ?
                       ORDER BY id LIMIT 1
                     )
                     RETURNING {COLS}"
                ),
                params![account_id, now],
                raw,
            )
            .optional()?;
        r.map(to_row).transpose()
    }

    pub fn mark_sent(&self, id: i64) -> Result<()> {
        self.conn.lock().execute("UPDATE outbox SET state = 'sent', last_error = NULL WHERE id = ?", [id])?;
        Ok(())
    }

    /// Records a failed attempt: back to `pending` with exponential backoff, or
    /// `failed` for good after [`MAX_ATTEMPTS`].
    pub fn mark_failed(&self, id: i64, error: &str, now: i64) -> Result<()> {
        let conn = self.conn.lock();
        let attempts: Option<i64> =
            conn.query_row("SELECT attempts FROM outbox WHERE id = ?", [id], |r| r.get(0)).optional()?;
        let Some(attempts) = attempts else { return Ok(()) };
        if attempts >= i64::from(MAX_ATTEMPTS) {
            conn.execute("UPDATE outbox SET state = 'failed', last_error = ? WHERE id = ?", params![error, id])?;
        } else {
            let backoff = (BACKOFF_BASE_MS as f64 * 2f64.powi(attempts as i32 - 1)) as i64;
            conn.execute(
                "UPDATE outbox SET state = 'pending', last_error = ?, next_attempt_at = ? WHERE id = ?",
                params![error, now + backoff, id],
            )?;
        }
        Ok(())
    }

    pub fn retry_outbox_item(&self, id: i64) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE outbox SET state = 'pending', attempts = 0, next_attempt_at = 0 WHERE id = ? AND state = 'failed'",
            [id],
        )?;
        Ok(())
    }

    /// Marks items left `sending` by a crash as failed; returns how many.
    pub fn recover_interrupted(&self) -> Result<usize> {
        Ok(self.conn.lock().execute(
            "UPDATE outbox SET state = 'failed',
               last_error = 'interrupted — may or may not have been sent; retry manually'
             WHERE state = 'sending'",
            [],
        )?)
    }

    /// The account's non-sent items, newest first.
    pub fn list_outbox(&self, account_id: i64) -> Result<Vec<OutboxRow>> {
        let conn = self.conn.lock();
        let mut stmt =
            conn.prepare(&format!("SELECT {COLS} FROM outbox WHERE account_id = ? AND state != 'sent' ORDER BY id DESC"))?;
        let rows = stmt.query_map([account_id], raw)?.collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter().map(to_row).collect()
    }
}

#[cfg(test)]
mod tests {
    use gn_core::settings::Settings;
    use gn_core::types::{ComposePayload, OutboxState};

    use super::{BACKOFF_BASE_MS, MAX_ATTEMPTS};
    use crate::testutil::{store, store_with_account};

    fn payload() -> ComposePayload {
        ComposePayload {
            from: "me@example.com".into(),
            to: vec!["a@x.com".into()],
            subject: "s".into(),
            text: "t".into(),
            html: "<p>t</p>".into(),
            ..Default::default()
        }
    }

    #[test]
    fn enqueue_claim_mark_sent_lifecycle() {
        let (s, a) = store_with_account();
        let id = s.enqueue(a, &payload(), 0, 0).unwrap();
        let claimed = s.claim_next(a, 1000).unwrap().unwrap();
        assert_eq!(claimed.id, id);
        assert_eq!(claimed.state, OutboxState::Sending);
        assert_eq!(claimed.attempts, 1);
        assert_eq!(claimed.payload, payload());
        assert!(s.claim_next(a, 1000).unwrap().is_none()); // nothing else pending
        s.mark_sent(id).unwrap();
        assert!(s.list_outbox(a).unwrap().is_empty()); // sent rows are hidden
    }

    #[test]
    fn mark_failed_schedules_an_exponential_backoff_retry() {
        let (s, a) = store_with_account();
        let id = s.enqueue(a, &payload(), 0, 0).unwrap();
        s.claim_next(a, 1000).unwrap();
        s.mark_failed(id, "network down", 1000).unwrap();
        let row = &s.list_outbox(a).unwrap()[0];
        assert_eq!(row.state, OutboxState::Pending);
        assert_eq!(row.last_error.as_deref(), Some("network down"));
        assert_eq!(row.next_attempt_at, 1000 + BACKOFF_BASE_MS); // attempt 1 → base * 2^0
        assert!(s.claim_next(a, 1000).unwrap().is_none()); // not due yet
        assert_eq!(s.claim_next(a, 1000 + BACKOFF_BASE_MS).unwrap().unwrap().id, id);
        // Second failure doubles the delay.
        s.mark_failed(id, "again", 5000).unwrap();
        assert_eq!(s.list_outbox(a).unwrap()[0].next_attempt_at, 5000 + BACKOFF_BASE_MS * 2);
    }

    fn exhaust(s: &crate::Store, a: i64, id: i64) -> i64 {
        let mut now = 0;
        for i in 0..MAX_ATTEMPTS {
            now += BACKOFF_BASE_MS * 2i64.pow(MAX_ATTEMPTS);
            assert!(s.claim_next(a, now).unwrap().is_some());
            s.mark_failed(id, &format!("fail {}", i + 1), now).unwrap();
        }
        now
    }

    #[test]
    fn after_max_attempts_the_item_goes_to_failed_and_is_no_longer_claimable() {
        let (s, a) = store_with_account();
        let id = s.enqueue(a, &payload(), 0, 0).unwrap();
        let now = exhaust(&s, a, id);
        assert_eq!(s.list_outbox(a).unwrap()[0].state, OutboxState::Failed);
        assert!(s.claim_next(a, now + BACKOFF_BASE_MS * 1000).unwrap().is_none());
    }

    #[test]
    fn retry_outbox_item_revives_a_failed_item() {
        let (s, a) = store_with_account();
        let id = s.enqueue(a, &payload(), 0, 0).unwrap();
        let now = exhaust(&s, a, id);
        s.retry_outbox_item(id).unwrap();
        let row = &s.list_outbox(a).unwrap()[0];
        assert_eq!(row.state, OutboxState::Pending);
        assert_eq!(row.attempts, 0);
        assert_eq!(s.claim_next(a, now).unwrap().unwrap().id, id);
    }

    #[test]
    fn recover_interrupted_marks_orphaned_sending_rows_as_failed() {
        let (s, a) = store_with_account();
        s.enqueue(a, &payload(), 0, 0).unwrap();
        s.claim_next(a, 1000).unwrap(); // row is now 'sending'
        assert_eq!(s.recover_interrupted().unwrap(), 1);
        let row = &s.list_outbox(a).unwrap()[0];
        assert_eq!(row.state, OutboxState::Failed);
        assert_eq!(row.last_error.as_deref(), Some("interrupted — may or may not have been sent; retry manually"));
        assert!(s.claim_next(a, 1000).unwrap().is_none());
        assert_eq!(s.recover_interrupted().unwrap(), 0);
    }

    #[test]
    fn claims_are_per_account_and_oldest_first() {
        let (s, a) = store_with_account();
        let other = s.upsert_account("b@example.com", b"rt").unwrap().id;
        let first = s.enqueue(a, &payload(), 0, 0).unwrap();
        s.enqueue(a, &ComposePayload { subject: "second".into(), ..payload() }, 0, 0).unwrap();
        assert!(s.claim_next(other, 1000).unwrap().is_none());
        assert_eq!(s.claim_next(a, 1000).unwrap().unwrap().id, first);
    }

    #[test]
    fn enqueue_with_delay_is_invisible_to_claim_next_until_the_window_passes() {
        let (s, a) = store_with_account();
        let id = s.enqueue(a, &payload(), 10_000, 1000).unwrap();
        assert!(s.claim_next(a, 5000).unwrap().is_none());
        assert_eq!(s.claim_next(a, 11_001).unwrap().unwrap().id, id);
    }

    #[test]
    fn cancel_pending_returns_the_payload_and_removes_the_row_but_never_after_claim() {
        let (s, a) = store_with_account();
        let id = s.enqueue(a, &payload(), 10_000, 1000).unwrap();
        assert_eq!(s.cancel_pending(id).unwrap().unwrap().subject, "s");
        assert!(s.cancel_pending(id).unwrap().is_none());
        let id2 = s.enqueue(a, &payload(), 0, 1000).unwrap();
        s.claim_next(a, 2000).unwrap();
        assert!(s.cancel_pending(id2).unwrap().is_none()); // already sending
    }

    #[test]
    fn undo_window_ms_reflects_the_current_setting_and_drives_the_enqueue_delay() {
        let (s, a) = store_with_account();
        assert_eq!(s.undo_window_ms().unwrap(), 10_000); // default 10s
        let mut settings = Settings::default();
        settings.undo_send_seconds = gn_core::settings::UndoSendSeconds::S30;
        s.set_settings(&settings).unwrap();
        assert_eq!(s.undo_window_ms().unwrap(), 30_000);
        let id = s.enqueue(a, &payload(), s.undo_window_ms().unwrap(), 1000).unwrap();
        assert!(s.claim_next(a, 30_000).unwrap().is_none());
        assert_eq!(s.claim_next(a, 31_001).unwrap().unwrap().id, id);
    }

    #[test]
    fn discard_outbox_item_removes_only_failed_rows() {
        let s = store();
        let a = s.upsert_account("a@x.com", b"rt").unwrap().id;
        let id = s.enqueue(a, &payload(), 0, 1000).unwrap();
        s.discard_outbox_item(id).unwrap();
        assert_eq!(s.list_outbox(a).unwrap().len(), 1); // still pending, not discarded
        s.with_conn(|c| c.execute("UPDATE outbox SET state = 'failed' WHERE id = ?", [id]).unwrap());
        s.discard_outbox_item(id).unwrap();
        assert!(s.list_outbox(a).unwrap().is_empty());
    }
}
