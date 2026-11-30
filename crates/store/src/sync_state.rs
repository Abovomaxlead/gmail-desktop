//! SQLite persistence for the `sync_state` table, one row per account tracking
//! Gmail sync progress: the latest history ID for incremental sync, and the
//! backfill cursor/completion flag for the initial full-mailbox backfill.

use rusqlite::{OptionalExtension, ToSql, params};

use crate::{Result, Store};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyncStateRow {
    pub history_id: Option<String>,
    pub backfill_cursor: Option<String>,
    pub backfill_done: bool,
}

impl Store {
    /// The account's sync progress; an account without a row reads as "nothing synced".
    pub fn get_sync_state(&self, account_id: i64) -> Result<SyncStateRow> {
        let row = self
            .conn
            .lock()
            .query_row(
                "SELECT history_id, backfill_cursor, backfill_done FROM sync_state WHERE account_id = ?",
                [account_id],
                |r| Ok(SyncStateRow { history_id: r.get(0)?, backfill_cursor: r.get(1)?, backfill_done: r.get::<_, i64>(2)? == 1 }),
            )
            .optional()?;
        Ok(row.unwrap_or_default())
    }

    // `col` is always one of this module's literals, never caller input.
    fn upsert_sync_col(&self, account_id: i64, col: &str, value: &dyn ToSql) -> Result<()> {
        self.conn.lock().execute(
            &format!(
                "INSERT INTO sync_state (account_id, {col}) VALUES (?, ?)
                 ON CONFLICT(account_id) DO UPDATE SET {col} = excluded.{col}"
            ),
            params![account_id, value],
        )?;
        Ok(())
    }

    pub fn set_history_id(&self, account_id: i64, history_id: &str) -> Result<()> {
        self.upsert_sync_col(account_id, "history_id", &history_id)
    }

    pub fn set_backfill_cursor(&self, account_id: i64, cursor: Option<&str>) -> Result<()> {
        self.upsert_sync_col(account_id, "backfill_cursor", &cursor)
    }

    pub fn mark_backfill_done(&self, account_id: i64) -> Result<()> {
        self.upsert_sync_col(account_id, "backfill_done", &1i64)
    }
}

#[cfg(test)]
mod tests {
    use super::SyncStateRow;
    use crate::testutil::store_with_account;

    #[test]
    fn an_account_without_a_row_reads_as_nothing_synced() {
        let (s, a) = store_with_account();
        assert_eq!(s.get_sync_state(a).unwrap(), SyncStateRow::default());
    }

    #[test]
    fn history_cursor_and_done_flag_upsert_independently() {
        let (s, a) = store_with_account();
        s.set_history_id(a, "123").unwrap();
        s.set_backfill_cursor(a, Some("page-2")).unwrap();
        assert_eq!(
            s.get_sync_state(a).unwrap(),
            SyncStateRow { history_id: Some("123".into()), backfill_cursor: Some("page-2".into()), backfill_done: false }
        );
        s.set_history_id(a, "456").unwrap();
        s.set_backfill_cursor(a, None).unwrap();
        s.mark_backfill_done(a).unwrap();
        assert_eq!(
            s.get_sync_state(a).unwrap(),
            SyncStateRow { history_id: Some("456".into()), backfill_cursor: None, backfill_done: true }
        );
    }

    #[test]
    fn sync_state_is_per_account() {
        let (s, a) = store_with_account();
        let b = s.upsert_account("b@example.com", b"rt").unwrap().id;
        s.set_history_id(a, "1").unwrap();
        assert_eq!(s.get_sync_state(b).unwrap().history_id, None);
    }
}
