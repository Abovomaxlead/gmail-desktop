//! SQLite persistence for locally cached drafts (the `drafts` table): upsert,
//! list, delete, and count draft rows per account, plus `replace_draft_rows`
//! which reconciles a freshly-fetched remote snapshot with any drafts
//! autosaved locally after the snapshot was taken.

use gn_core::types::{ComposePayload, DraftRow};
use rusqlite::{Connection, params};

use crate::{Result, Store};

pub(crate) fn count_drafts_on(conn: &Connection, account_id: i64) -> Result<u32> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM drafts WHERE account_id = ?", [account_id], |r| r.get(0))?;
    Ok(n as u32)
}

impl Store {
    pub fn upsert_draft_row(&self, account_id: i64, row: &DraftRow) -> Result<()> {
        self.conn.lock().execute(
            "INSERT INTO drafts (account_id, draft_id, payload, updated_at) VALUES (?, ?, ?, ?)
             ON CONFLICT(account_id, draft_id) DO UPDATE SET payload = excluded.payload, updated_at = excluded.updated_at",
            params![account_id, row.draft_id, serde_json::to_string(&row.payload)?, row.updated_at],
        )?;
        Ok(())
    }

    /// Newest first. A row whose payload no longer parses is skipped (and logged)
    /// rather than failing the whole listing.
    pub fn list_draft_rows(&self, account_id: i64) -> Result<Vec<DraftRow>> {
        let conn = self.conn.lock();
        let mut stmt =
            conn.prepare("SELECT draft_id, payload, updated_at FROM drafts WHERE account_id = ? ORDER BY updated_at DESC")?;
        let raw = stmt
            .query_map([account_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(raw
            .into_iter()
            .filter_map(|(draft_id, payload, updated_at)| match serde_json::from_str::<ComposePayload>(&payload) {
                Ok(payload) => Some(DraftRow { draft_id, payload, updated_at }),
                Err(e) => {
                    log::warn!("skipping unreadable draft {draft_id}: {e}");
                    None
                }
            })
            .collect())
    }

    pub fn delete_draft_row(&self, account_id: i64, draft_id: &str) -> Result<()> {
        self.conn.lock().execute("DELETE FROM drafts WHERE account_id = ? AND draft_id = ?", params![account_id, draft_id])?;
        Ok(())
    }

    pub fn count_drafts(&self, account_id: i64) -> Result<u32> {
        count_drafts_on(&self.conn.lock(), account_id)
    }

    /// Replaces the local snapshot with a freshly-fetched remote one, without
    /// clobbering drafts that were autosaved locally *after* the snapshot was
    /// taken (e.g. while the list/get round trip was in flight).
    /// - Rows last touched at or before `snapshot_at` are stale and are dropped.
    /// - Rows touched after `snapshot_at` are newer than what we just fetched and
    ///   survive until the next refresh reconciles them.
    pub fn replace_draft_rows(&self, account_id: i64, rows: &[DraftRow], snapshot_at: i64) -> Result<()> {
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction()?;
        tx.execute("DELETE FROM drafts WHERE account_id = ? AND updated_at <= ?", params![account_id, snapshot_at])?;
        {
            let mut upsert = tx.prepare(
                "INSERT INTO drafts (account_id, draft_id, payload, updated_at) VALUES (?, ?, ?, ?)
                 ON CONFLICT(account_id, draft_id) DO UPDATE SET payload = excluded.payload, updated_at = excluded.updated_at
                 WHERE drafts.updated_at <= ?",
            )?;
            for r in rows {
                upsert.execute(params![account_id, r.draft_id, serde_json::to_string(&r.payload)?, r.updated_at, snapshot_at])?;
            }
        }
        Ok(tx.commit()?)
    }
}

#[cfg(test)]
mod tests {
    use gn_core::types::{ComposePayload, DraftRow};

    use crate::testutil::store_with_account;

    fn payload() -> ComposePayload {
        ComposePayload {
            from: "me@x.com".into(),
            to: vec!["bob@y.com".into()],
            subject: "Draft hi".into(),
            text: "hello".into(),
            html: "<p>hello</p>".into(),
            ..Default::default()
        }
    }

    fn row(id: &str, updated_at: i64) -> DraftRow {
        DraftRow { draft_id: id.into(), payload: payload(), updated_at }
    }

    fn ids(s: &crate::Store, a: i64) -> Vec<String> {
        let mut v: Vec<_> = s.list_draft_rows(a).unwrap().into_iter().map(|r| r.draft_id).collect();
        v.sort();
        v
    }

    #[test]
    fn upsert_creates_then_updates_one_row_and_round_trips_the_payload() {
        let (s, a) = store_with_account();
        s.upsert_draft_row(a, &row("d1", 1)).unwrap();
        let mut updated = row("d1", 2);
        updated.payload.label_ids = Some(vec!["Label_1".into()]);
        s.upsert_draft_row(a, &updated).unwrap();
        assert_eq!(s.list_draft_rows(a).unwrap(), vec![updated]);
        assert_eq!(s.count_drafts(a).unwrap(), 1);
    }

    #[test]
    fn list_is_newest_first() {
        let (s, a) = store_with_account();
        s.upsert_draft_row(a, &row("old", 1)).unwrap();
        s.upsert_draft_row(a, &row("new", 5)).unwrap();
        let order: Vec<_> = s.list_draft_rows(a).unwrap().into_iter().map(|r| r.draft_id).collect();
        assert_eq!(order, ["new", "old"]);
    }

    #[test]
    fn discarding_one_draft_leaves_the_others_alone_and_is_scoped_to_the_account() {
        let (s, a) = store_with_account();
        let other = s.upsert_account("other@x.com", b"rt").unwrap().id;
        s.upsert_draft_row(a, &row("d1", 1)).unwrap();
        s.upsert_draft_row(a, &row("d2", 2)).unwrap();
        s.upsert_draft_row(other, &row("d1", 3)).unwrap();
        s.delete_draft_row(a, "d1").unwrap();
        assert_eq!(ids(&s, a), ["d2"]);
        assert_eq!(ids(&s, other), ["d1"]);
    }

    #[test]
    fn replace_draft_rows_replaces_stale_rows_from_the_remote_snapshot() {
        let (s, a) = store_with_account();
        s.upsert_draft_row(a, &row("stale", 10)).unwrap();
        s.replace_draft_rows(a, &[row("d9", 1234)], 5000).unwrap();
        assert_eq!(ids(&s, a), ["d9"]);
    }

    #[test]
    fn replace_draft_rows_preserves_a_locally_autosaved_draft_newer_than_the_snapshot() {
        let (s, a) = store_with_account();
        let future = 9_000_000_000_000;
        let mut local = row("local-only", future);
        local.payload.draft_id = Some("local-only".into());
        s.upsert_draft_row(a, &local).unwrap();
        s.replace_draft_rows(a, &[row("d9", 1234)], 5000).unwrap();
        assert_eq!(ids(&s, a), ["d9", "local-only"]);
        let kept = s.list_draft_rows(a).unwrap().into_iter().find(|r| r.draft_id == "local-only").unwrap();
        assert_eq!(kept.updated_at, future);
    }

    #[test]
    fn replace_draft_rows_does_not_overwrite_a_newer_local_row_with_the_same_id() {
        let (s, a) = store_with_account();
        let mut local = row("d9", 9000);
        local.payload.subject = "local edit".into();
        s.upsert_draft_row(a, &local).unwrap();
        s.replace_draft_rows(a, &[row("d9", 1234)], 5000).unwrap();
        let rows = s.list_draft_rows(a).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].payload.subject, "local edit");
    }

    #[test]
    fn an_unreadable_payload_is_skipped_not_fatal() {
        let (s, a) = store_with_account();
        s.upsert_draft_row(a, &row("good", 1)).unwrap();
        s.with_conn(|c| {
            c.execute("INSERT INTO drafts (account_id, draft_id, payload, updated_at) VALUES (?, 'bad', 'not json', 2)", [a]).unwrap();
        });
        assert_eq!(ids(&s, a), ["good"]);
    }
}
