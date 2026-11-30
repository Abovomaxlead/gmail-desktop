/**
 * SQLite database bootstrap and schema migrations (better-sqlite3). Defines the
 * append-only MIGRATIONS array (accounts, labels, threads, messages, outbox,
 * sync_state, image_allowances, snoozes, drafts, transfers, messages_fts,
 * settings, compose_templates, and pending_actions tables) applied in order via
 * PRAGMA user_version,
 * and openDb()/migrate() to initialize a database file with WAL mode and foreign keys on.
 */

import Database from 'better-sqlite3'

export type DB = Database.Database

// Shared by migration 11 and ensureAdditiveTables so the two can never drift.
const COMPOSE_TEMPLATES_DDL = `
  CREATE TABLE IF NOT EXISTS compose_templates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    html TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
  );
`

// Shared by the pending-actions migration and ensureAdditiveTables, same
// drift reason as COMPOSE_TEMPLATES_DDL above.
const PENDING_ACTIONS_DDL = `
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
`

// Migration N brings user_version from N to N+1. Append only — never edit a
// shipped migration.
const MIGRATIONS: string[] = [
  `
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
  `,
  `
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
  `,
  `
  ALTER TABLE messages ADD COLUMN label_ids TEXT NOT NULL DEFAULT '[]';
  `,
  `
  CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
  );
  `,
  `
  ALTER TABLE accounts ADD COLUMN color TEXT;
  ALTER TABLE accounts ADD COLUMN badge_enabled INTEGER NOT NULL DEFAULT 1;
  `,
  `
  ALTER TABLE messages ADD COLUMN header_date INTEGER;
  `,
  `
  ALTER TABLE accounts ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0;
  `,
  `
  ALTER TABLE accounts ADD COLUMN notify_sound TEXT NOT NULL DEFAULT 'chime';
  `,
  `
  CREATE INDEX IF NOT EXISTS transfers_dedupe
    ON transfers (source_account_id, message_id, target_account_id);
  `,
  `
  ALTER TABLE labels ADD COLUMN label_list_visibility TEXT;
  ALTER TABLE labels ADD COLUMN message_list_visibility TEXT;
  `,
  `
  ALTER TABLE transfers ADD COLUMN kind TEXT NOT NULL DEFAULT 'copy';
  ALTER TABLE transfers ADD COLUMN target_message_id TEXT;
  `,
  COMPOSE_TEMPLATES_DDL,
  PENDING_ACTIONS_DDL,
]

export function openDb(path: string): DB {
  const db = new Database(path)
  db.pragma('journal_mode = WAL')
  db.pragma('foreign_keys = ON')
  migrate(db)
  ensureAdditiveTables(db)
  ensureAdditiveColumns(db)
  return db
}

export function migrate(db: DB): void {
  const current = db.pragma('user_version', { simple: true }) as number
  for (let v = current; v < MIGRATIONS.length; v++) {
    try {
      db.transaction(() => {
        db.exec(MIGRATIONS[v])
        db.pragma(`user_version = ${v + 1}`)
      })()
    } catch (e) {
      // A column this migration adds can already exist: an earlier build's
      // ensureAdditiveColumns net (version-independent) created it before this
      // ALTER was appended as a dedicated migration, so a DB sitting below this
      // index re-runs the ALTER against an existing column. The additive intent
      // is already satisfied — mark the migration applied instead of crashing.
      if (!isDuplicateColumnError(e)) throw e
      db.pragma(`user_version = ${v + 1}`)
    }
  }
}

function isDuplicateColumnError(e: unknown): boolean {
  return e instanceof Error && /duplicate column name/i.test(e.message)
}

// Tables whose presence must not depend on the user_version counter, for the
// same drift reason as ADDITIVE_COLUMNS: a database carried over from a
// sibling branch can sit at a version >= this branch's migration count, so
// the migration that would create the table never runs at all. Re-assert on
// every open — a no-op once the table exists.
const ADDITIVE_TABLES: string[] = [COMPOSE_TEMPLATES_DDL, PENDING_ACTIONS_DDL]

export function ensureAdditiveTables(db: DB): void {
  for (const ddl of ADDITIVE_TABLES) {
    db.exec(ddl)
  }
}

// Additive columns whose presence must not depend on the user_version counter.
// user_version drifts across feature branches (each adds migrations at the same
// index), so a DB carried over from another branch can sit at a version >= this
// branch's migration count and skip an ALTER it never actually ran. Re-assert
// those columns idempotently on every open — a no-op once they exist.
const ADDITIVE_COLUMNS: { table: string; column: string; ddl: string }[] = [
  { table: 'transfers', column: 'kind', ddl: `kind TEXT NOT NULL DEFAULT 'copy'` },
  { table: 'transfers', column: 'target_message_id', ddl: `target_message_id TEXT` },
]

export function ensureAdditiveColumns(db: DB): void {
  for (const { table, column, ddl } of ADDITIVE_COLUMNS) {
    const cols = db.pragma(`table_info(${table})`) as { name: string }[]
    if (!cols.some((c) => c.name === column)) {
      db.exec(`ALTER TABLE ${table} ADD COLUMN ${ddl}`)
    }
  }
}
