//! SQLite persistence for the `snoozes` table: schedule/cancel a thread's
//! snooze wake time, list an account's currently snoozed threads (joined with
//! thread data), count snoozes, and find snoozes across all accounts whose
//! wake time has passed (for the snooze-wake background job).

use gn_core::types::SnoozedThread;
use rusqlite::{Connection, params};

use crate::threads::get_thread_on;
use crate::{Result, Store};

/// A snooze whose wake time has passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueSnooze {
    pub account_id: i64,
    pub thread_id: String,
}

pub(crate) fn count_snoozes_on(conn: &Connection, account_id: i64) -> Result<u32> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM snoozes WHERE account_id = ?", [account_id], |r| r.get(0))?;
    Ok(n as u32)
}

impl Store {
    pub fn add_snooze(&self, account_id: i64, thread_id: &str, wake_at: i64) -> Result<()> {
        self.conn.lock().execute(
            "INSERT INTO snoozes (account_id, thread_id, wake_at) VALUES (?, ?, ?)
             ON CONFLICT(account_id, thread_id) DO UPDATE SET wake_at = excluded.wake_at",
            params![account_id, thread_id, wake_at],
        )?;
        Ok(())
    }

    pub fn remove_snooze(&self, account_id: i64, thread_id: &str) -> Result<()> {
        self.conn.lock().execute("DELETE FROM snoozes WHERE account_id = ? AND thread_id = ?", params![account_id, thread_id])?;
        Ok(())
    }

    /// Snoozed threads by wake time; a snooze whose thread row is gone is skipped.
    pub fn list_snoozed_threads(&self, account_id: i64) -> Result<Vec<SnoozedThread>> {
        let conn = self.conn.lock();
        let rows = {
            let mut stmt = conn.prepare("SELECT thread_id, wake_at FROM snoozes WHERE account_id = ? ORDER BY wake_at")?;
            stmt.query_map([account_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut out = Vec::with_capacity(rows.len());
        for (thread_id, wake_at) in rows {
            if let Some(thread) = get_thread_on(&conn, account_id, &thread_id)? {
                out.push(SnoozedThread { thread, wake_at });
            }
        }
        Ok(out)
    }

    pub fn count_snoozes(&self, account_id: i64) -> Result<u32> {
        count_snoozes_on(&self.conn.lock(), account_id)
    }

    /// Snoozes across all accounts whose wake time is `<= now`, earliest first.
    pub fn due_snoozes(&self, now: i64) -> Result<Vec<DueSnooze>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT account_id, thread_id FROM snoozes WHERE wake_at <= ? ORDER BY wake_at")?;
        let rows = stmt
            .query_map([now], |r| Ok(DueSnooze { account_id: r.get(0)?, thread_id: r.get(1)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::DueSnooze;
    use crate::testutil::store_with_account;
    use crate::threads::fixtures::thread;

    #[test]
    fn due_snoozes_returns_only_elapsed_wake_times_across_accounts_earliest_first() {
        let (s, a) = store_with_account();
        let b = s.upsert_account("b@example.com", b"rt").unwrap().id;
        s.add_snooze(a, "t-late", 2000).unwrap();
        s.add_snooze(b, "t-early", 500).unwrap();
        s.add_snooze(a, "t-future", 9000).unwrap();
        assert_eq!(
            s.due_snoozes(2000).unwrap(),
            vec![
                DueSnooze { account_id: b, thread_id: "t-early".into() },
                DueSnooze { account_id: a, thread_id: "t-late".into() },
            ]
        );
        assert!(s.due_snoozes(100).unwrap().is_empty());
    }

    #[test]
    fn add_snooze_reschedules_and_list_joins_thread_data() {
        let (s, a) = store_with_account();
        s.upsert_thread(a, &thread("t1", 7, false, &["INBOX"])).unwrap();
        s.add_snooze(a, "t1", 1000).unwrap();
        s.add_snooze(a, "t1", 3000).unwrap();
        s.add_snooze(a, "gone", 2000).unwrap(); // thread row missing: skipped
        let list = s.list_snoozed_threads(a).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].thread.id, "t1");
        assert_eq!(list[0].wake_at, 3000);
        assert_eq!(s.count_snoozes(a).unwrap(), 2);
        s.remove_snooze(a, "t1").unwrap();
        s.remove_snooze(a, "gone").unwrap();
        assert_eq!(s.count_snoozes(a).unwrap(), 0);
    }
}
