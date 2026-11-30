//! SQLite persistence for the `accounts` table: create/lookup accounts by
//! email, read/update the (opaque, already encrypted) refresh token,
//! connection state, notification/badge/color/sound preferences, drag-to-reorder
//! sort order, and local account removal (which cascades to every
//! account-scoped table).

use gn_core::sound::NotifySoundId;
use gn_core::types::{AccountRow, ConnectionState};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::{Result, Store};

const ACCOUNT_COLUMNS: &str = "id, email, connection_state, notifications_muted, color, badge_enabled, notify_sound";

fn state_str(s: ConnectionState) -> &'static str {
    match s {
        ConnectionState::Connected => "connected",
        ConnectionState::ReconnectNeeded => "reconnect_needed",
    }
}

fn to_account(r: &Row<'_>) -> rusqlite::Result<AccountRow> {
    let state: String = r.get(2)?;
    let sound: String = r.get(6)?;
    Ok(AccountRow {
        id: r.get(0)?,
        email: r.get(1)?,
        connection_state: if state == "reconnect_needed" {
            ConnectionState::ReconnectNeeded
        } else {
            ConnectionState::Connected
        },
        notifications_muted: r.get::<_, i64>(3)? == 1,
        color: r.get(4)?,
        badge_enabled: r.get::<_, i64>(5)? == 1,
        notify_sound: NotifySoundId::parse_or_default(&sound),
    })
}

/// The lowercased email of an account, or `""` when it does not exist.
pub(crate) fn account_email_on(conn: &Connection, account_id: i64) -> Result<String> {
    let email: Option<String> =
        conn.query_row("SELECT email FROM accounts WHERE id = ?", [account_id], |r| r.get(0)).optional()?;
    Ok(email.unwrap_or_default().to_lowercase())
}

fn account_by_email_on(conn: &Connection, email: &str) -> Result<Option<AccountRow>> {
    Ok(conn
        .query_row(&format!("SELECT {ACCOUNT_COLUMNS} FROM accounts WHERE email = ?"), [email], to_account)
        .optional()?)
}

impl Store {
    /// Inserts the account, or (same email) replaces its token and marks it connected.
    pub fn upsert_account(&self, email: &str, refresh_token_enc: &[u8]) -> Result<AccountRow> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO accounts (email, refresh_token_enc, connection_state)
             VALUES (?, ?, 'connected')
             ON CONFLICT(email) DO UPDATE SET
               refresh_token_enc = excluded.refresh_token_enc,
               connection_state = 'connected'",
            params![email, refresh_token_enc],
        )?;
        account_by_email_on(&conn, email)?.ok_or_else(|| anyhow::anyhow!("account {email} vanished after upsert"))
    }

    /// All accounts in the user's order. `sort_order` is the drag-to-reorder
    /// position (Accounts settings); it defaults to 0 for every account, so a
    /// store that has never been reordered falls back to id (insertion) order.
    pub fn list_accounts(&self) -> Result<Vec<AccountRow>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(&format!("SELECT {ACCOUNT_COLUMNS} FROM accounts ORDER BY sort_order, id"))?;
        let rows = stmt.query_map([], to_account)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Persists a user-defined account order: `sort_order` becomes the index of
    /// each id in `ordered_ids`.
    pub fn reorder_accounts(&self, ordered_ids: &[i64]) -> Result<()> {
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare("UPDATE accounts SET sort_order = ? WHERE id = ?")?;
            for (i, id) in ordered_ids.iter().enumerate() {
                stmt.execute(params![i as i64, id])?;
            }
        }
        Ok(tx.commit()?)
    }

    pub fn get_account_by_email(&self, email: &str) -> Result<Option<AccountRow>> {
        account_by_email_on(&self.conn.lock(), email)
    }

    pub fn get_account(&self, account_id: i64) -> Result<Option<AccountRow>> {
        Ok(self
            .conn
            .lock()
            .query_row(&format!("SELECT {ACCOUNT_COLUMNS} FROM accounts WHERE id = ?"), [account_id], to_account)
            .optional()?)
    }

    /// The stored token bytes (opaque: encrypted by the caller), if any.
    pub fn get_refresh_token_enc(&self, account_id: i64) -> Result<Option<Vec<u8>>> {
        let token: Option<Option<Vec<u8>>> = self
            .conn
            .lock()
            .query_row("SELECT refresh_token_enc FROM accounts WHERE id = ?", [account_id], |r| r.get(0))
            .optional()?;
        Ok(token.flatten())
    }

    pub fn set_connection_state(&self, account_id: i64, state: ConnectionState) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE accounts SET connection_state = ? WHERE id = ?",
            params![state_str(state), account_id],
        )?;
        Ok(())
    }

    pub fn set_notifications_muted(&self, account_id: i64, muted: bool) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE accounts SET notifications_muted = ? WHERE id = ?",
            params![muted as i64, account_id],
        )?;
        Ok(())
    }

    /// `None` clears the override (deselect affordance in Settings) back to the
    /// default accent/hash-color behavior.
    pub fn set_color(&self, account_id: i64, color: Option<&str>) -> Result<()> {
        self.conn.lock().execute("UPDATE accounts SET color = ? WHERE id = ?", params![color, account_id])?;
        Ok(())
    }

    pub fn set_badge_enabled(&self, account_id: i64, enabled: bool) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE accounts SET badge_enabled = ? WHERE id = ?",
            params![enabled as i64, account_id],
        )?;
        Ok(())
    }

    pub fn set_notify_sound(&self, account_id: i64, sound: NotifySoundId) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE accounts SET notify_sound = ? WHERE id = ?",
            params![sound.as_str(), account_id],
        )?;
        Ok(())
    }

    /// Local sign-out only: deletes the account row. Every account-scoped table
    /// (labels, threads, messages, outbox, sync_state, image_allowances,
    /// snoozes, drafts, transfers) references `accounts(id) ON DELETE CASCADE`
    /// and `open_db` turns on `PRAGMA foreign_keys`, so this single delete
    /// cascades through all of them. Nothing is revoked remotely.
    pub fn remove_account(&self, account_id: i64) -> Result<()> {
        self.conn.lock().execute("DELETE FROM accounts WHERE id = ?", [account_id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use gn_core::sound::NotifySoundId;
    use gn_core::types::ConnectionState;

    use crate::testutil::store;

    #[test]
    fn upsert_account_inserts_and_returns_the_row() {
        let s = store();
        let a = s.upsert_account("a@example.com", b"tok-1").unwrap();
        assert_eq!(a.email, "a@example.com");
        assert_eq!(a.connection_state, ConnectionState::Connected);
        assert_eq!(s.list_accounts().unwrap().len(), 1);
        assert_eq!(s.get_refresh_token_enc(a.id).unwrap().as_deref(), Some(&b"tok-1"[..]));
    }

    #[test]
    fn upsert_account_on_existing_email_replaces_the_token_and_reconnects() {
        let s = store();
        let a = s.upsert_account("a@example.com", b"tok-1").unwrap();
        s.set_connection_state(a.id, ConnectionState::ReconnectNeeded).unwrap();
        let again = s.upsert_account("a@example.com", b"tok-2").unwrap();
        assert_eq!(again.id, a.id);
        assert_eq!(again.connection_state, ConnectionState::Connected);
        assert_eq!(s.get_refresh_token_enc(a.id).unwrap().as_deref(), Some(&b"tok-2"[..]));
        assert_eq!(s.list_accounts().unwrap().len(), 1);
    }

    #[test]
    fn get_account_by_email_returns_none_for_unknown_email() {
        assert_eq!(store().get_account_by_email("nobody@example.com").unwrap(), None);
    }

    #[test]
    fn a_fresh_account_defaults_to_no_color_and_badge_enabled() {
        let a = store().upsert_account("a@example.com", b"tok-1").unwrap();
        assert_eq!(a.color, None);
        assert!(a.badge_enabled);
        assert!(!a.notifications_muted);
    }

    #[test]
    fn set_color_round_trips_a_color_and_can_clear_it() {
        let s = store();
        let a = s.upsert_account("a@example.com", b"tok-1").unwrap();
        s.set_color(a.id, Some("#0b57d0")).unwrap();
        assert_eq!(s.get_account_by_email("a@example.com").unwrap().unwrap().color.as_deref(), Some("#0b57d0"));
        s.set_color(a.id, None).unwrap();
        assert_eq!(s.get_account_by_email("a@example.com").unwrap().unwrap().color, None);
    }

    #[test]
    fn set_badge_enabled_and_muted_round_trip_both_directions() {
        let s = store();
        let a = s.upsert_account("a@example.com", b"tok-1").unwrap();
        s.set_badge_enabled(a.id, false).unwrap();
        assert!(!s.get_account(a.id).unwrap().unwrap().badge_enabled);
        s.set_badge_enabled(a.id, true).unwrap();
        assert!(s.get_account(a.id).unwrap().unwrap().badge_enabled);
        s.set_notifications_muted(a.id, true).unwrap();
        assert!(s.get_account(a.id).unwrap().unwrap().notifications_muted);
    }

    #[test]
    fn remove_account_deletes_the_row_and_cascades_to_threads_and_messages() {
        let s = store();
        let a = s.upsert_account("a@example.com", b"tok-1").unwrap();
        s.with_conn(|c| {
            c.execute("INSERT INTO threads (account_id, id) VALUES (?, 't1')", [a.id]).unwrap();
            c.execute("INSERT INTO messages (account_id, id, thread_id) VALUES (?, 'm1', 't1')", [a.id]).unwrap();
        });
        s.remove_account(a.id).unwrap();
        assert!(s.list_accounts().unwrap().is_empty());
        s.with_conn(|c| {
            let t: i64 = c.query_row("SELECT count(*) FROM threads WHERE account_id = ?", [a.id], |r| r.get(0)).unwrap();
            let m: i64 = c.query_row("SELECT count(*) FROM messages WHERE account_id = ?", [a.id], |r| r.get(0)).unwrap();
            assert_eq!((t, m), (0, 0));
        });
    }

    #[test]
    fn list_accounts_defaults_to_id_order_and_reorder_persists_a_custom_order() {
        let s = store();
        let a = s.upsert_account("a@example.com", b"t").unwrap().id;
        let b = s.upsert_account("b@example.com", b"t").unwrap().id;
        let c = s.upsert_account("c@example.com", b"t").unwrap().id;
        let emails = |s: &crate::Store| s.list_accounts().unwrap().into_iter().map(|x| x.email).collect::<Vec<_>>();
        let ids = |s: &crate::Store| s.list_accounts().unwrap().into_iter().map(|x| x.id).collect::<Vec<_>>();
        assert_eq!(emails(&s), ["a@example.com", "b@example.com", "c@example.com"]);
        s.reorder_accounts(&[c, a, b]).unwrap();
        assert_eq!(ids(&s), [c, a, b]);
        assert_eq!(ids(&s), [c, a, b]);
        s.reorder_accounts(&[b, c, a]).unwrap();
        assert_eq!(ids(&s), [b, c, a]);
    }

    #[test]
    fn a_fresh_account_defaults_to_the_chime_sound_and_set_notify_sound_persists() {
        let s = store();
        let a = s.upsert_account("a@example.com", b"t").unwrap();
        assert_eq!(a.notify_sound, NotifySoundId::Chime);
        s.set_notify_sound(a.id, NotifySoundId::Pop).unwrap();
        assert_eq!(s.get_account(a.id).unwrap().unwrap().notify_sound, NotifySoundId::Pop);
        s.set_notify_sound(a.id, NotifySoundId::None).unwrap();
        assert_eq!(s.get_account(a.id).unwrap().unwrap().notify_sound, NotifySoundId::None);
    }
}
