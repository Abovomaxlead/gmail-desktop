//! SQLite persistence and queue logic for cross-account label/message copy
//! jobs (the `transfers` table): enqueue, claim-next for two connected
//! accounts, mark done/failed with backoff, recover interrupted jobs, dedupe
//! already-copied messages against still-existing target labels, and forget
//! transfers tied to a deleted label.

use std::collections::HashMap;

use gn_core::types::{TransferKind, TransferRow, TransferState};
use rusqlite::{OptionalExtension, Row, params};

use crate::{Result, Store};

pub const TRANSFER_MAX_ATTEMPTS: u32 = 5;
pub const TRANSFER_BACKOFF_BASE_MS: i64 = 30_000;

const COLS: &str = "id, source_account_id, target_account_id, message_id, thread_subject, target_label_id, unread, \
     kind, target_message_id, state, attempts, last_error";

fn kind_str(k: TransferKind) -> &'static str {
    match k {
        TransferKind::Copy => "copy",
        TransferKind::Label => "label",
    }
}

fn state_of(s: &str) -> TransferState {
    match s {
        "copying" => TransferState::Copying,
        "done" => TransferState::Done,
        "failed" => TransferState::Failed,
        _ => TransferState::Pending,
    }
}

fn to_row(r: &Row<'_>) -> rusqlite::Result<TransferRow> {
    let kind: String = r.get(7)?;
    let state: String = r.get(9)?;
    Ok(TransferRow {
        id: r.get(0)?,
        source_account_id: r.get(1)?,
        target_account_id: r.get(2)?,
        message_id: r.get(3)?,
        thread_subject: r.get(4)?,
        target_label_id: r.get(5)?,
        unread: r.get::<_, i64>(6)? == 1,
        kind: if kind == "label" { TransferKind::Label } else { TransferKind::Copy },
        target_message_id: r.get(8)?,
        state: state_of(&state),
        attempts: r.get::<_, i64>(10)? as u32,
        last_error: r.get(11)?,
    })
}

/// A transfer to queue; the store fills in id, state and attempts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnqueueTransfer {
    pub source_account_id: i64,
    pub target_account_id: i64,
    pub message_id: String,
    pub thread_subject: String,
    pub target_label_id: String,
    pub unread: bool,
    pub kind: TransferKind,
    /// Only meaningful for `Label` rows whose target copy is already known.
    pub target_message_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LabelDragTargets {
    /// Source messages not yet in the target account — import them under the label.
    pub to_import: Vec<String>,
    /// Source messages already in the target account under some OTHER label — just add this label.
    pub to_apply: Vec<ApplyTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyTarget {
    pub message_id: String,
    pub target_message_id: Option<String>,
}

impl Store {
    pub fn enqueue_transfers(&self, rows: &[EnqueueTransfer]) -> Result<()> {
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO transfers (source_account_id, target_account_id, message_id, thread_subject, target_label_id, unread, kind, target_message_id)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )?;
            for r in rows {
                stmt.execute(params![
                    r.source_account_id,
                    r.target_account_id,
                    r.message_id,
                    r.thread_subject,
                    r.target_label_id,
                    r.unread as i64,
                    kind_str(r.kind),
                    r.target_message_id,
                ])?;
            }
        }
        Ok(tx.commit()?)
    }

    /// Takes the oldest due pending transfer whose source and target accounts
    /// are both connected, marking it `copying` and counting the attempt.
    pub fn claim_next_transfer(&self, now: i64) -> Result<Option<TransferRow>> {
        Ok(self
            .conn
            .lock()
            .query_row(
                &format!(
                    "UPDATE transfers SET state = 'copying', attempts = attempts + 1
                     WHERE id = (
                       SELECT t.id FROM transfers t
                       JOIN accounts src ON src.id = t.source_account_id
                       JOIN accounts tgt ON tgt.id = t.target_account_id
                       WHERE t.state = 'pending' AND t.next_attempt_at <= ?
                         AND src.connection_state = 'connected' AND tgt.connection_state = 'connected'
                       ORDER BY t.id LIMIT 1
                     )
                     RETURNING {COLS}"
                ),
                [now],
                to_row,
            )
            .optional()?)
    }

    pub fn mark_transfer_done(&self, id: i64, target_message_id: Option<&str>) -> Result<()> {
        let conn = self.conn.lock();
        match target_message_id {
            Some(t) => conn.execute(
                "UPDATE transfers SET state = 'done', last_error = NULL, target_message_id = ? WHERE id = ?",
                params![t, id],
            )?,
            None => conn.execute("UPDATE transfers SET state = 'done', last_error = NULL WHERE id = ?", [id])?,
        };
        Ok(())
    }

    /// Backfills the resolved target-account message id onto a row (used by 'label' rows).
    pub fn set_target_message_id(&self, id: i64, target_message_id: &str) -> Result<()> {
        self.conn.lock().execute("UPDATE transfers SET target_message_id = ? WHERE id = ?", params![target_message_id, id])?;
        Ok(())
    }

    pub fn mark_transfer_failed(&self, id: i64, error: &str, now: i64) -> Result<()> {
        let conn = self.conn.lock();
        let attempts: Option<i64> =
            conn.query_row("SELECT attempts FROM transfers WHERE id = ?", [id], |r| r.get(0)).optional()?;
        let Some(attempts) = attempts else { return Ok(()) };
        if attempts >= i64::from(TRANSFER_MAX_ATTEMPTS) {
            conn.execute("UPDATE transfers SET state = 'failed', last_error = ? WHERE id = ?", params![error, id])?;
        } else {
            let backoff = (TRANSFER_BACKOFF_BASE_MS as f64 * 2f64.powi(attempts as i32 - 1)) as i64;
            conn.execute(
                "UPDATE transfers SET state = 'pending', last_error = ?, next_attempt_at = ? WHERE id = ?",
                params![error, now + backoff, id],
            )?;
        }
        Ok(())
    }

    pub fn retry_transfer(&self, id: i64) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE transfers SET state = 'pending', attempts = 0, next_attempt_at = 0 WHERE id = ? AND state = 'failed'",
            [id],
        )?;
        Ok(())
    }

    pub fn discard_transfer(&self, id: i64) -> Result<()> {
        self.conn.lock().execute("DELETE FROM transfers WHERE id = ? AND state = 'failed'", [id])?;
        Ok(())
    }

    /// Marks transfers left `copying` by a crash as failed; returns how many.
    pub fn recover_interrupted_transfers(&self) -> Result<usize> {
        Ok(self.conn.lock().execute(
            "UPDATE transfers SET state = 'failed',
               last_error = 'interrupted — the copy may or may not have completed; retry manually'
             WHERE state = 'copying'",
            [],
        )?)
    }

    /// Splits `message_ids` into those to import into the target account and
    /// those already there under another label (which only need the label).
    pub fn plan_label_targets(
        &self,
        source_account_id: i64,
        target_account_id: i64,
        message_ids: &[String],
        target_label_id: &str,
    ) -> Result<LabelDragTargets> {
        if message_ids.is_empty() {
            return Ok(LabelDragTargets::default());
        }
        let conn = self.conn.lock();
        // Every still-live copy row for these messages (a copy counts only while the
        // label it landed under still exists — a deleted label means the copy is gone).
        let mut stmt = conn.prepare(
            "SELECT t.message_id, t.target_label_id, t.target_message_id FROM transfers t
             WHERE t.source_account_id = ? AND t.target_account_id = ?
               AND t.state IN ('pending', 'copying', 'done')
               AND t.message_id IN (SELECT value FROM json_each(?))
               AND EXISTS (
                 SELECT 1 FROM labels l
                 WHERE l.account_id = t.target_account_id AND l.id = t.target_label_id
               )",
        )?;
        let rows = stmt
            .query_map(params![source_account_id, target_account_id, serde_json::to_string(message_ids)?], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        // message id -> (already under the dragged label, first known target message id)
        let mut by_message: HashMap<&str, (bool, Option<&str>)> = HashMap::new();
        for (message_id, label, target_message_id) in &rows {
            let entry = by_message.entry(message_id.as_str()).or_insert((false, None));
            entry.0 |= label == target_label_id;
            entry.1 = entry.1.or(target_message_id.as_deref());
        }

        let mut plan = LabelDragTargets::default();
        for message_id in message_ids {
            match by_message.get(message_id.as_str()) {
                None => plan.to_import.push(message_id.clone()), // never copied here yet
                Some((true, _)) => {}                            // already under (or queued for) this label
                Some((false, target)) => plan.to_apply.push(ApplyTarget {
                    message_id: message_id.clone(),
                    target_message_id: target.map(str::to_owned),
                }),
            }
        }
        Ok(plan)
    }

    /// Deletes every transfer into `target_label_id` of the target account (any
    /// state), so a deleted label's messages become importable again.
    pub fn forget_transfers_for_label(&self, target_account_id: i64, target_label_id: &str) -> Result<usize> {
        Ok(self.conn.lock().execute(
            "DELETE FROM transfers WHERE target_account_id = ? AND target_label_id = ?",
            params![target_account_id, target_label_id],
        )?)
    }

    /// Everything not yet done, newest first.
    pub fn list_active_transfers(&self) -> Result<Vec<TransferRow>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(&format!("SELECT {COLS} FROM transfers WHERE state != 'done' ORDER BY id DESC"))?;
        let rows = stmt.query_map([], to_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use gn_core::types::{ConnectionState, TransferKind, TransferState};

    use super::{ApplyTarget, EnqueueTransfer};
    use crate::Store;
    use crate::labels::LabelUpsert;
    use crate::testutil::store;
    use gn_core::types::LabelType;

    fn xfer(source: i64, target: i64, message_id: &str, label: &str) -> EnqueueTransfer {
        EnqueueTransfer {
            source_account_id: source,
            target_account_id: target,
            message_id: message_id.into(),
            thread_subject: "s".into(),
            target_label_id: label.into(),
            unread: false,
            kind: TransferKind::Copy,
            target_message_id: None,
        }
    }

    fn seed() -> (Store, i64, i64) {
        let s = store();
        let a = s.upsert_account("personal@x.com", b"rt").unwrap().id;
        let b = s.upsert_account("work@x.com", b"rt").unwrap().id;
        (s, a, b)
    }

    fn set_state(s: &Store, message_id: &str, state: &str) {
        s.with_conn(|c| c.execute("UPDATE transfers SET state = ? WHERE message_id = ?", [state, message_id]).unwrap());
    }

    fn id_of(s: &Store, message_id: &str) -> i64 {
        s.with_conn(|c| c.query_row("SELECT id FROM transfers WHERE message_id = ?", [message_id], |r| r.get(0)).unwrap())
    }

    fn user_label(id: &str) -> LabelUpsert {
        LabelUpsert {
            id: id.into(),
            name: id.into(),
            kind: LabelType::User,
            color: None,
            label_list_visibility: None,
            message_list_visibility: None,
        }
    }

    #[test]
    fn claim_respects_next_attempt_at_and_marks_copying() {
        let (s, a, b) = seed();
        s.enqueue_transfers(&[EnqueueTransfer { unread: true, ..xfer(a, b, "m1", "INBOX") }]).unwrap();
        s.with_conn(|c| c.execute("UPDATE transfers SET next_attempt_at = 5000", []).unwrap());
        assert!(s.claim_next_transfer(1000).unwrap().is_none());
        let claimed = s.claim_next_transfer(6000).unwrap().unwrap();
        assert_eq!(claimed.state, TransferState::Copying);
        assert_eq!(claimed.attempts, 1);
        assert!(claimed.unread);
        assert_eq!(claimed.kind, TransferKind::Copy);
    }

    #[test]
    fn claim_holds_a_transfer_while_the_source_or_target_needs_reconnect() {
        let (s, a, b) = seed();
        s.enqueue_transfers(&[xfer(a, b, "m1", "INBOX")]).unwrap();
        s.set_connection_state(a, ConnectionState::ReconnectNeeded).unwrap();
        assert!(s.claim_next_transfer(1000).unwrap().is_none());
        let row = &s.list_active_transfers().unwrap()[0];
        assert_eq!((row.state, row.attempts), (TransferState::Pending, 0));
        s.set_connection_state(a, ConnectionState::Connected).unwrap();
        s.set_connection_state(b, ConnectionState::ReconnectNeeded).unwrap();
        assert!(s.claim_next_transfer(1000).unwrap().is_none());
    }

    #[test]
    fn failures_back_off_and_eventually_stick_as_failed_and_interrupted_copies_recover_as_failed() {
        let (s, a, b) = seed();
        s.enqueue_transfers(&[xfer(a, b, "m1", "INBOX")]).unwrap();
        let claimed = s.claim_next_transfer(1000).unwrap().unwrap();
        s.mark_transfer_failed(claimed.id, "boom", 1000).unwrap();
        let row = s.list_active_transfers().unwrap().remove(0);
        assert_eq!((row.state, row.attempts), (TransferState::Pending, 1)); // first failure → retry scheduled
        assert_eq!(row.last_error.as_deref(), Some("boom"));
        s.with_conn(|c| assert_eq!(c.query_row("SELECT next_attempt_at FROM transfers", [], |r| r.get::<_, i64>(0)).unwrap(), 31_000));
        for _ in 0..5 {
            s.with_conn(|c| c.execute("UPDATE transfers SET next_attempt_at = 0", []).unwrap());
            if let Some(t) = s.claim_next_transfer(1000).unwrap() {
                s.mark_transfer_failed(t.id, "boom", 1000).unwrap();
            }
        }
        assert_eq!(s.list_active_transfers().unwrap()[0].state, TransferState::Failed);

        set_state(&s, "m1", "copying");
        assert_eq!(s.recover_interrupted_transfers().unwrap(), 1);
        assert_eq!(s.list_active_transfers().unwrap()[0].state, TransferState::Failed);
    }

    #[test]
    fn done_rows_are_not_active_and_record_the_target_message_id() {
        let (s, a, b) = seed();
        s.enqueue_transfers(&[xfer(a, b, "m1", "INBOX")]).unwrap();
        let t = s.claim_next_transfer(1000).unwrap().unwrap();
        s.mark_transfer_done(t.id, Some("tgt-42")).unwrap();
        assert!(s.list_active_transfers().unwrap().is_empty());
        let tgt: String = s.with_conn(|c| {
            c.query_row("SELECT target_message_id FROM transfers WHERE source_account_id = ? AND target_account_id = ?", [a, b], |r| r.get(0))
                .unwrap()
        });
        assert_eq!(tgt, "tgt-42");
    }

    #[test]
    fn label_rows_keep_their_kind_and_known_target_and_can_be_backfilled() {
        let (s, a, b) = seed();
        s.enqueue_transfers(&[
            EnqueueTransfer { kind: TransferKind::Label, target_message_id: Some("tgt-9".into()), ..xfer(a, b, "m1", "Y") },
            EnqueueTransfer { kind: TransferKind::Label, ..xfer(a, b, "m2", "Y") },
        ])
        .unwrap();
        s.set_target_message_id(id_of(&s, "m2"), "found-tgt").unwrap();
        let rows = s.list_active_transfers().unwrap();
        assert!(rows.iter().all(|r| r.kind == TransferKind::Label));
        let by_msg = |m: &str| rows.iter().find(|r| r.message_id == m).unwrap().target_message_id.clone();
        assert_eq!(by_msg("m1").as_deref(), Some("tgt-9"));
        assert_eq!(by_msg("m2").as_deref(), Some("found-tgt"));
        // A done mark without an id keeps the recorded one.
        s.mark_transfer_done(id_of(&s, "m1"), None).unwrap();
        assert_eq!(s.list_active_transfers().unwrap().len(), 1);
    }

    #[test]
    fn retry_and_discard_only_touch_failed_rows() {
        let (s, a, b) = seed();
        s.enqueue_transfers(&[xfer(a, b, "m1", "INBOX")]).unwrap();
        let id = id_of(&s, "m1");
        s.retry_transfer(id).unwrap();
        s.discard_transfer(id).unwrap();
        assert_eq!(s.list_active_transfers().unwrap().len(), 1);
        set_state(&s, "m1", "failed");
        s.with_conn(|c| c.execute("UPDATE transfers SET attempts = 5, next_attempt_at = 99", []).unwrap());
        s.retry_transfer(id).unwrap();
        let row = &s.list_active_transfers().unwrap()[0];
        assert_eq!((row.state, row.attempts), (TransferState::Pending, 0));
        set_state(&s, "m1", "failed");
        s.discard_transfer(id).unwrap();
        assert!(s.list_active_transfers().unwrap().is_empty());
    }

    fn plan_setup() -> (Store, i64, i64) {
        let s = store();
        s.with_conn(|c| c.execute("INSERT INTO accounts (id, email) VALUES (1, 'a@x.com'), (2, 'b@x.com')", []).unwrap());
        // Target label Y (the one being dragged) and label X (a prior copy target).
        s.replace_labels(2, &[user_label("Y"), user_label("X")]).unwrap();
        (s, 1, 2)
    }

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn plan_imports_messages_the_target_account_has_never_seen() {
        let (s, a, b) = plan_setup();
        let plan = s.plan_label_targets(a, b, &strs(&["m1", "m2"]), "Y").unwrap();
        assert_eq!(plan.to_import, ["m1", "m2"]);
        assert!(plan.to_apply.is_empty());
        assert_eq!(s.plan_label_targets(a, b, &[], "Y").unwrap(), Default::default());
    }

    #[test]
    fn plan_applies_the_label_to_a_message_already_copied_under_another_label() {
        let (s, a, b) = plan_setup();
        s.enqueue_transfers(&[EnqueueTransfer { target_message_id: Some("tgt-m1".into()), ..xfer(a, b, "m1", "X") }]).unwrap();
        s.mark_transfer_done(id_of(&s, "m1"), Some("tgt-m1")).unwrap();
        let plan = s.plan_label_targets(a, b, &strs(&["m1", "m2"]), "Y").unwrap();
        assert_eq!(plan.to_import, ["m2"]);
        assert_eq!(plan.to_apply, [ApplyTarget { message_id: "m1".into(), target_message_id: Some("tgt-m1".into()) }]);
    }

    #[test]
    fn plan_reports_a_null_target_message_id_for_old_copies_that_never_recorded_one() {
        let (s, a, b) = plan_setup();
        s.enqueue_transfers(&[xfer(a, b, "m1", "X")]).unwrap();
        set_state(&s, "m1", "done");
        let plan = s.plan_label_targets(a, b, &strs(&["m1"]), "Y").unwrap();
        assert_eq!(plan.to_apply, [ApplyTarget { message_id: "m1".into(), target_message_id: None }]);
        assert!(plan.to_import.is_empty());
    }

    #[test]
    fn plan_skips_a_message_already_under_the_dragged_label() {
        let (s, a, b) = plan_setup();
        s.enqueue_transfers(&[EnqueueTransfer { target_message_id: Some("tgt-m1".into()), ..xfer(a, b, "m1", "Y") }]).unwrap();
        set_state(&s, "m1", "done");
        assert_eq!(s.plan_label_targets(a, b, &strs(&["m1"]), "Y").unwrap(), Default::default());
    }

    #[test]
    fn plan_imports_again_when_the_only_prior_copy_row_failed() {
        let (s, a, b) = plan_setup();
        s.enqueue_transfers(&[xfer(a, b, "m1", "Y")]).unwrap();
        set_state(&s, "m1", "failed");
        let plan = s.plan_label_targets(a, b, &strs(&["m1"]), "Y").unwrap();
        assert_eq!(plan.to_import, ["m1"]);
        assert!(plan.to_apply.is_empty());
    }

    #[test]
    fn plan_imports_again_when_the_only_prior_copy_landed_under_a_since_deleted_label() {
        let (s, a, b) = plan_setup();
        s.enqueue_transfers(&[EnqueueTransfer { target_message_id: Some("tgt-m1".into()), ..xfer(a, b, "m1", "GONE") }]).unwrap();
        set_state(&s, "m1", "done");
        let plan = s.plan_label_targets(a, b, &strs(&["m1"]), "Y").unwrap();
        assert_eq!(plan.to_import, ["m1"]);
        assert!(plan.to_apply.is_empty());
    }

    #[test]
    fn forget_transfers_for_label_deletes_only_matching_rows_in_any_state_and_re_enables_copying() {
        let (s, a, b) = plan_setup();
        s.replace_labels(b, &[user_label("L"), user_label("OTHER")]).unwrap();
        s.enqueue_transfers(&[xfer(a, b, "m1", "L"), xfer(a, b, "m2", "L"), xfer(a, b, "m5", "L"), xfer(a, b, "m6", "L")]).unwrap();
        set_state(&s, "m1", "done");
        set_state(&s, "m5", "copying");
        set_state(&s, "m6", "failed");
        // A different label in the same target account — must survive.
        s.enqueue_transfers(&[xfer(a, b, "m3", "OTHER")]).unwrap();
        // Same label id but a different target account — must survive.
        s.with_conn(|c| c.execute("INSERT INTO accounts (id, email) VALUES (3, 'c@x.com')", []).unwrap());
        s.enqueue_transfers(&[xfer(a, 3, "m4", "L")]).unwrap();

        assert_eq!(s.forget_transfers_for_label(b, "L").unwrap(), 4);
        let mut remaining: Vec<String> =
            s.with_conn(|c| c.prepare("SELECT message_id FROM transfers ORDER BY message_id").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect());
        remaining.sort();
        assert_eq!(remaining, ["m3", "m4"]);

        let plan = s.plan_label_targets(a, b, &strs(&["m1", "m2", "m3"]), "L").unwrap();
        let mut to_import = plan.to_import;
        to_import.sort();
        assert_eq!(to_import, ["m1", "m2"]);
        assert_eq!(s.forget_transfers_for_label(b, "NOPE").unwrap(), 0);
    }
}
