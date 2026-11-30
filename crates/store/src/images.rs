//! SQLite persistence for the `image_allowances` table, which tracks which
//! senders (per account) the user has approved for auto-loading external
//! images in message bodies.

use rusqlite::{OptionalExtension, params};

use crate::{Result, Store};

impl Store {
    pub fn is_image_allowed(&self, account_id: i64, sender_email: &str) -> Result<bool> {
        let hit: Option<i64> = self
            .conn
            .lock()
            .query_row(
                "SELECT 1 FROM image_allowances WHERE account_id = ? AND sender_email = ?",
                params![account_id, sender_email.to_lowercase()],
                |r| r.get(0),
            )
            .optional()?;
        Ok(hit.is_some())
    }

    /// Idempotent.
    pub fn allow_images(&self, account_id: i64, sender_email: &str) -> Result<()> {
        self.conn.lock().execute(
            "INSERT OR IGNORE INTO image_allowances (account_id, sender_email) VALUES (?, ?)",
            params![account_id, sender_email.to_lowercase()],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::testutil::store;

    #[test]
    fn image_allowance_is_per_account_and_per_sender_case_insensitive_and_idempotent() {
        let s = store();
        let a = s.upsert_account("a@example.com", b"rt").unwrap().id;
        let b = s.upsert_account("b@example.com", b"rt").unwrap().id;
        assert!(!s.is_image_allowed(a, "news@shop.com").unwrap());
        s.allow_images(a, "news@shop.com").unwrap();
        s.allow_images(a, "News@Shop.com").unwrap(); // second call must not fail
        assert!(s.is_image_allowed(a, "NEWS@shop.com").unwrap());
        assert!(!s.is_image_allowed(b, "news@shop.com").unwrap());
        assert!(!s.is_image_allowed(a, "other@shop.com").unwrap());
    }
}
