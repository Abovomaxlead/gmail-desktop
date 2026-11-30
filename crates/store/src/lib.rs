//! `gn-store`: the SQLite persistence layer of Gmail Native. A [`Store`] wraps
//! one connection behind a mutex (so it is `Send + Sync` and can be shared via
//! `Arc`) and exposes the per-table operations as methods, one module per
//! table family, mirroring the Electron build's `src/main/store/*.ts`. The
//! schema and its migrations are byte-identical to the Electron build, so the
//! same database file opens unchanged.
//!
//! Units: app-level timestamps are epoch milliseconds; the `created_at`
//! columns defaulting to `unixepoch()` are epoch seconds (only
//! `compose_templates.created_at` is ever exposed, as stored).
//!
//! Cross-module reuse inside one lock goes through the `*_on` helpers taking a
//! `&Connection`; the mutex is not reentrant, so a `Store` method must never
//! call another `Store` method.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;
use rusqlite::Connection;

pub mod accounts;
pub mod action_queue;
pub mod compose_templates;
pub mod contacts;
pub mod db;
pub mod drafts;
pub mod images;
pub mod labels;
pub mod outbox;
pub mod search;
pub mod sendas;
pub mod settings;
pub mod snoozes;
pub mod sync_state;
pub mod threads;
pub mod transfers;
pub mod view_counts;

pub use action_queue::{PendingAction, PendingKind};
pub use labels::LabelUpsert;
pub use outbox::{BACKOFF_BASE_MS, MAX_ATTEMPTS};
pub use snoozes::DueSnooze;
pub use sync_state::SyncStateRow;
pub use transfers::{EnqueueTransfer, LabelDragTargets, TRANSFER_BACKOFF_BASE_MS, TRANSFER_MAX_ATTEMPTS};

pub type Result<T> = anyhow::Result<T>;

/// The local database. Cheap to share (`Arc<Store>`); every method locks the
/// connection for its duration.
pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    /// Opens (creating and migrating) the database file at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Ok(Self { conn: Mutex::new(db::open_db(path)?) })
    }

    /// A fresh, fully migrated in-memory database.
    pub fn open_in_memory() -> Result<Self> {
        Self::open(":memory:")
    }

    /// Wraps an already opened and migrated connection.
    pub fn from_connection(conn: Connection) -> Self {
        Self { conn: Mutex::new(conn) }
    }

    /// Runs `f` with the locked connection: the escape hatch for ad-hoc SQL.
    pub fn with_conn<T>(&self, f: impl FnOnce(&Connection) -> T) -> T {
        f(&self.conn.lock())
    }
}

/// Current wall-clock time as epoch milliseconds.
pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Parses a JSON array of strings stored in a TEXT column; anything else
/// (corrupt or foreign data) reads as an empty list rather than failing a listing.
pub(crate) fn parse_string_list(json: &str) -> Vec<String> {
    match serde_json::from_str::<serde_json::Value>(json) {
        Ok(serde_json::Value::Array(items)) => {
            items.into_iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::*;

    pub fn store() -> Store {
        Store::open_in_memory().expect("open in-memory store")
    }

    /// A store with one account `a@example.com`; returns its id.
    pub fn store_with_account() -> (Store, i64) {
        let s = store();
        let id = s.upsert_account("a@example.com", b"rt").expect("upsert account").id;
        (s, id)
    }
}
