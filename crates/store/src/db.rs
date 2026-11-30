//! SQLite database bootstrap and schema migrations. Defines the append-only
//! `MIGRATIONS` list (verbatim from the Electron build: accounts, labels,
//! threads, messages, outbox, sync_state, image_allowances, snoozes, drafts,
//! transfers, messages_fts, settings, compose_templates and pending_actions)
//! applied in order via `PRAGMA user_version`, plus `open_db`, which opens a
//! file with WAL mode and foreign keys on, migrates it and re-asserts the
//! additive tables/columns that must not depend on the version counter.

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

use crate::Result;

// Shared by migration 11 and ensure_additive_tables so the two can never drift.
const COMPOSE_TEMPLATES_DDL: &str = "
  CREATE TABLE IF NOT EXISTS compose_templates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    html TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
  );
";

// Shared by the pending-actions migration and ensure_additive_tables, same
// drift reason as COMPOSE_TEMPLATES_DDL above.
const PENDING_ACTIONS_DDL: &str = "
  CREATE TABLE IF NOT EXISTS pending_actions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL,
    thread_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    add_labels TEXT NOT NULL DEFAULT '[]',
    remove_labels TEXT NOT NULL DEFAULT '[]',
    created_at INTEGER NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    next_attempt_at INTEGER NOT NULL DEFAULT 0,
    last_error TEXT
  );
  CREATE INDEX IF NOT EXISTS pending_actions_due
    ON pending_actions (account_id, next_attempt_at);
";

/// Migration N brings user_version from N to N+1. Append only — never edit a
/// shipped migration.
const MIGRATIONS: [&str; 13] = [
    "
  CREATE TABLE accounts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    email TEXT NOT NULL UNIQUE,
    refresh_token_enc BLOB,
    connection_state TEXT NOT NULL DEFAULT 'connected',
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
  );
  CREATE TABLE labels (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    name TEXT NOT NULL DEFAULT '',
    type TEXT NOT NULL DEFAULT 'user',
    PRIMARY KEY (account_id, id)
  );
  CREATE TABLE threads (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    snippet TEXT NOT NULL DEFAULT '',
    subject TEXT NOT NULL DEFAULT '',
    participants TEXT NOT NULL DEFAULT '',
    last_message_at INTEGER NOT NULL DEFAULT 0,
    unread INTEGER NOT NULL DEFAULT 0,
    label_ids TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (account_id, id)
  );
  CREATE INDEX threads_by_date ON threads (account_id, last_message_at DESC);
  CREATE TABLE messages (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    from_addr TEXT NOT NULL DEFAULT '',
    to_addrs TEXT NOT NULL DEFAULT '',
    cc_addrs TEXT NOT NULL DEFAULT '',
    subject TEXT NOT NULL DEFAULT '',
    date INTEGER NOT NULL DEFAULT 0,
    message_id_header TEXT NOT NULL DEFAULT '',
    references_header TEXT NOT NULL DEFAULT '',
    body_html TEXT,
    body_text TEXT,
    attachments TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (account_id, id)
  );
  CREATE INDEX messages_by_thread ON messages (account_id, thread_id, date);
  CREATE TABLE outbox (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    payload TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'pending',
    attempts INTEGER NOT NULL DEFAULT 0,
    next_attempt_at INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
  );
  CREATE TABLE sync_state (
    account_id INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    inbox_fetched_at INTEGER NOT NULL DEFAULT 0,
    history_id TEXT
  );
  CREATE TABLE image_allowances (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    sender_email TEXT NOT NULL,
    PRIMARY KEY (account_id, sender_email)
  );
  ",
    "
  ALTER TABLE sync_state ADD COLUMN backfill_cursor TEXT;
  ALTER TABLE sync_state ADD COLUMN backfill_done INTEGER NOT NULL DEFAULT 0;
  ALTER TABLE labels ADD COLUMN color TEXT;
  ALTER TABLE accounts ADD COLUMN notifications_muted INTEGER NOT NULL DEFAULT 0;
  CREATE TABLE snoozes (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    thread_id TEXT NOT NULL,
    wake_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, thread_id)
  );
  CREATE TABLE drafts (
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    draft_id TEXT NOT NULL,
    payload TEXT NOT NULL,
    updated_at INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, draft_id)
  );
  CREATE TABLE transfers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    target_account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    message_id TEXT NOT NULL,
    thread_subject TEXT NOT NULL DEFAULT '',
    target_label_id TEXT NOT NULL DEFAULT 'INBOX',
    unread INTEGER NOT NULL DEFAULT 0,
    state TEXT NOT NULL DEFAULT 'pending',
    attempts INTEGER NOT NULL DEFAULT 0,
    next_attempt_at INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
  );
  CREATE VIRTUAL TABLE messages_fts USING fts5(subject, from_addr, to_addrs, body);
  CREATE TRIGGER messages_fts_ai AFTER INSERT ON messages BEGIN
    INSERT INTO messages_fts (rowid, subject, from_addr, to_addrs, body)
    VALUES (new.rowid, new.subject, new.from_addr, new.to_addrs, coalesce(new.body_text, ''));
  END;
  CREATE TRIGGER messages_fts_ad AFTER DELETE ON messages BEGIN
    DELETE FROM messages_fts WHERE rowid = old.rowid;
  END;
  CREATE TRIGGER messages_fts_au AFTER UPDATE ON messages BEGIN
    DELETE FROM messages_fts WHERE rowid = old.rowid;
    INSERT INTO messages_fts (rowid, subject, from_addr, to_addrs, body)
    VALUES (new.rowid, new.subject, new.from_addr, new.to_addrs, coalesce(new.body_text, ''));
  END;
  INSERT INTO messages_fts (rowid, subject, from_addr, to_addrs, body)
  SELECT rowid, subject, from_addr, to_addrs, coalesce(body_text, '') FROM messages;
  ",
    "
  ALTER TABLE messages ADD COLUMN label_ids TEXT NOT NULL DEFAULT '[]';
  ",
    "
  CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
  );
  ",
    "
  ALTER TABLE accounts ADD COLUMN color TEXT;
  ALTER TABLE accounts ADD COLUMN badge_enabled INTEGER NOT NULL DEFAULT 1;
  ",
    "
  ALTER TABLE messages ADD COLUMN header_date INTEGER;
  ",
    "
  ALTER TABLE accounts ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0;
  ",
    "
  ALTER TABLE accounts ADD COLUMN notify_sound TEXT NOT NULL DEFAULT 'chime';
  ",
    "
  CREATE INDEX IF NOT EXISTS transfers_dedupe
    ON transfers (source_account_id, message_id, target_account_id);
  ",
    "
  ALTER TABLE labels ADD COLUMN label_list_visibility TEXT;
  ALTER TABLE labels ADD COLUMN message_list_visibility TEXT;
  ",
    "
  ALTER TABLE transfers ADD COLUMN kind TEXT NOT NULL DEFAULT 'copy';
  ALTER TABLE transfers ADD COLUMN target_message_id TEXT;
  ",
    COMPOSE_TEMPLATES_DDL,
    PENDING_ACTIONS_DDL,
];

/// The `user_version` of a fully migrated database.
pub const SCHEMA_VERSION: usize = MIGRATIONS.len();

/// Opens (creating if needed) the database at `path` (or `":memory:"`), turns
/// on WAL and foreign keys, migrates and re-asserts the additive schema.
pub fn open_db(path: impl AsRef<Path>) -> Result<Connection> {
    let mut conn = Connection::open(path)?;
    // journal_mode returns the resulting mode as a row, so it cannot go through `execute`.
    conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get::<_, String>(0))?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(Duration::from_secs(5))?;
    migrate(&mut conn)?;
    ensure_additive_tables(&conn)?;
    ensure_additive_columns(&conn)?;
    Ok(conn)
}

fn user_version(conn: &Connection) -> Result<usize> {
    let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    Ok(v.max(0) as usize)
}

/// Applies every migration above the database's `user_version`, each in its
/// own transaction.
pub fn migrate(conn: &mut Connection) -> Result<()> {
    let current = user_version(conn)?;
    for (v, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        let applied = (|| -> rusqlite::Result<()> {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", v + 1)?;
            tx.commit()
        })();
        match applied {
            Ok(()) => {}
            // A column this migration adds can already exist: an earlier build's
            // ensure_additive_columns net (version-independent) created it before this
            // ALTER was appended as a dedicated migration, so a DB sitting below this
            // index re-runs the ALTER against an existing column. The additive intent
            // is already satisfied — mark the migration applied instead of failing.
            Err(e) if is_duplicate_column_error(&e) => {
                conn.pragma_update(None, "user_version", v + 1)?;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn is_duplicate_column_error(e: &rusqlite::Error) -> bool {
    e.to_string().to_lowercase().contains("duplicate column name")
}

// Tables whose presence must not depend on the user_version counter, for the
// same drift reason as ADDITIVE_COLUMNS: a database carried over from a
// sibling branch can sit at a version >= this build's migration count, so the
// migration that would create the table never runs at all. Re-assert on every
// open — a no-op once the table exists.
const ADDITIVE_TABLES: [&str; 2] = [COMPOSE_TEMPLATES_DDL, PENDING_ACTIONS_DDL];

pub fn ensure_additive_tables(conn: &Connection) -> Result<()> {
    for ddl in ADDITIVE_TABLES {
        conn.execute_batch(ddl)?;
    }
    Ok(())
}

struct AdditiveColumn {
    table: &'static str,
    column: &'static str,
    ddl: &'static str,
}

// Additive columns whose presence must not depend on the user_version counter.
// user_version drifts across feature branches (each adds migrations at the same
// index), so a DB carried over from another branch can sit at a version >= this
// build's migration count and skip an ALTER it never actually ran. Re-assert
// those columns idempotently on every open — a no-op once they exist.
const ADDITIVE_COLUMNS: [AdditiveColumn; 2] = [
    AdditiveColumn { table: "transfers", column: "kind", ddl: "kind TEXT NOT NULL DEFAULT 'copy'" },
    AdditiveColumn { table: "transfers", column: "target_message_id", ddl: "target_message_id TEXT" },
];

pub fn ensure_additive_columns(conn: &Connection) -> Result<()> {
    for AdditiveColumn { table, column, ddl } in ADDITIVE_COLUMNS {
        let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
        let present = stmt
            .query_map([], |r| r.get::<_, String>("name"))?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .iter()
            .any(|c| c == column);
        drop(stmt);
        if !present {
            conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {ddl}"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(conn: &Connection, kinds: &str) -> Vec<String> {
        let mut stmt = conn
            .prepare(&format!("SELECT name FROM sqlite_master WHERE type IN ({kinds}) ORDER BY name"))
            .unwrap();
        stmt.query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect()
    }

    fn columns(conn: &Connection, table: &str) -> Vec<String> {
        let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})")).unwrap();
        stmt.query_map([], |r| r.get(1)).unwrap().map(|r| r.unwrap()).collect()
    }

    fn version(conn: &Connection) -> i64 {
        conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn open_db_creates_all_tables() {
        let conn = open_db(":memory:").unwrap();
        let tables = names(&conn, "'table'");
        for t in ["accounts", "labels", "threads", "messages", "outbox", "sync_state", "image_allowances", "compose_templates"] {
            assert!(tables.iter().any(|n| n == t), "missing table {t}");
        }
    }

    #[test]
    fn migrate_is_idempotent() {
        let mut conn = open_db(":memory:").unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), 13);
        assert_eq!(SCHEMA_VERSION, 13);
    }

    #[test]
    fn ensure_additive_columns_re_adds_transfers_columns_when_version_drift_skipped_the_migration() {
        let mut conn = open_db(":memory:").unwrap();
        // A DB carried over from another branch: version pushed past this build's
        // migration count, and the additive columns never actually added.
        conn.execute_batch("ALTER TABLE transfers DROP COLUMN kind; ALTER TABLE transfers DROP COLUMN target_message_id;")
            .unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        migrate(&mut conn).unwrap(); // no-op: version is ahead
        ensure_additive_columns(&conn).unwrap();
        let cols = columns(&conn, "transfers");
        assert!(cols.contains(&"kind".to_string()));
        assert!(cols.contains(&"target_message_id".to_string()));
        // Idempotent: a second call is a no-op.
        ensure_additive_columns(&conn).unwrap();
    }

    #[test]
    fn migrate_does_not_fail_when_an_additive_column_migration_reruns_against_a_present_column() {
        let mut conn = open_db(":memory:").unwrap(); // fully migrated: transfers.kind exists
        conn.pragma_update(None, "user_version", 10).unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), 13);
    }

    #[test]
    fn migration_4_creates_the_settings_table() {
        let conn = open_db(":memory:").unwrap();
        assert!(names(&conn, "'table'").contains(&"settings".to_string()));
        conn.prepare("SELECT key, value FROM settings").unwrap();
    }

    #[test]
    fn foreign_keys_are_enforced() {
        let conn = open_db(":memory:").unwrap();
        let err = conn.execute("INSERT INTO threads (account_id, id) VALUES (999, 't1')", []).unwrap_err();
        assert!(err.to_string().contains("FOREIGN KEY"), "{err}");
    }

    #[test]
    fn migration_2_creates_v2_tables_and_columns() {
        let conn = open_db(":memory:").unwrap();
        let names = names(&conn, "'table','trigger'");
        for t in ["snoozes", "drafts", "transfers", "messages_fts", "messages_fts_ai", "messages_fts_ad", "messages_fts_au"] {
            assert!(names.iter().any(|n| n == t), "missing {t}");
        }
        conn.prepare("SELECT backfill_cursor, backfill_done FROM sync_state").unwrap();
        conn.prepare("SELECT color FROM labels").unwrap();
        conn.prepare("SELECT notifications_muted FROM accounts").unwrap();
    }

    #[test]
    fn migration_3_adds_messages_label_ids() {
        let conn = open_db(":memory:").unwrap();
        conn.prepare("SELECT label_ids FROM messages").unwrap();
    }

    #[test]
    fn migration_5_adds_accounts_color_and_badge_enabled() {
        let conn = open_db(":memory:").unwrap();
        conn.execute("INSERT INTO accounts (email) VALUES ('a@example.com')", []).unwrap();
        let (color, badge): (Option<String>, i64) = conn
            .query_row("SELECT color, badge_enabled FROM accounts WHERE email = 'a@example.com'", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(color, None);
        assert_eq!(badge, 1);
    }

    #[test]
    fn migration_6_adds_nullable_messages_header_date() {
        let conn = open_db(":memory:").unwrap();
        conn.execute("INSERT INTO accounts (email) VALUES ('a@example.com')", []).unwrap();
        conn.execute("INSERT INTO messages (account_id, id, thread_id) VALUES (1, 'm1', 't1')", []).unwrap();
        let hd: Option<i64> = conn.query_row("SELECT header_date FROM messages WHERE id = 'm1'", [], |r| r.get(0)).unwrap();
        assert_eq!(hd, None);
    }

    #[test]
    fn fts_index_follows_message_insert_update_delete() {
        let conn = open_db(":memory:").unwrap();
        conn.execute("INSERT INTO accounts (email) VALUES ('a@example.com')", []).unwrap();
        conn.execute(
            "INSERT INTO messages (account_id, id, thread_id, from_addr, subject, body_text)
             VALUES (1, 'm1', 't1', 'Bob <bob@x.com>', 'Quarterly numbers', 'the spreadsheet is attached')",
            [],
        )
        .unwrap();
        let hits = |conn: &Connection| -> i64 {
            conn.query_row("SELECT count(*) FROM messages_fts WHERE messages_fts MATCH 'spreadsheet'", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(hits(&conn), 1);
        conn.execute("UPDATE messages SET body_text = 'totally different' WHERE id = 'm1'", []).unwrap();
        assert_eq!(hits(&conn), 0);
        conn.execute("DELETE FROM messages WHERE id = 'm1'", []).unwrap();
        let rows: i64 = conn.query_row("SELECT count(*) FROM messages_fts", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 0);
    }

    #[test]
    fn reopening_a_database_file_carried_from_a_sibling_branch_recreates_the_table() {
        let dir = std::env::temp_dir().join(format!("gn-store-drift-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("mail.db");
        {
            let first = open_db(&file).unwrap();
            // A database created on a branch where migration index 11 created another
            // table instead and left user_version at 12.
            first.execute_batch("DROP TABLE compose_templates; CREATE TABLE ai_chats (id INTEGER PRIMARY KEY);").unwrap();
            first.pragma_update(None, "user_version", 12).unwrap();
        }
        let second = open_db(&file).unwrap();
        let n: i64 = second.query_row("SELECT count(*) FROM compose_templates", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
        drop(second);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_database_written_by_the_electron_schema_reopens_cleanly() {
        let dir = std::env::temp_dir().join(format!("gn-store-electron-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("gmail-native.db");
        {
            // Exactly what the Electron build leaves behind: the migrations applied
            // with nothing else, WAL on.
            let conn = open_db(&file).unwrap();
            conn.execute("INSERT INTO accounts (email, refresh_token_enc) VALUES ('a@x.com', x'01020304')", []).unwrap();
            conn.execute("INSERT INTO settings (key, value) VALUES ('accent', '\"red\"')", []).unwrap();
        }
        let store = crate::Store::open(&file).unwrap();
        let accounts = store.list_accounts().unwrap();
        assert_eq!(accounts.len(), 1);
        assert_eq!(store.get_refresh_token_enc(accounts[0].id).unwrap(), Some(vec![1, 2, 3, 4]));
        assert_eq!(store.get_settings().unwrap().accent, gn_core::settings::AccentName::Red);
        drop(store);
        std::fs::remove_dir_all(&dir).ok();
    }
}
