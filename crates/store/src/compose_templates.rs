//! SQLite persistence for user-saved compose layouts (the `compose_templates`
//! table): list newest-first, create from the current message body, rename and
//! delete. Templates are global, not per-account — a layout is the user's own
//! boilerplate, not account state. `created_at` is epoch seconds (the column's
//! `unixepoch()` default), exposed as stored.

use gn_core::types::ComposeTemplate;
use rusqlite::{Row, params};

use crate::{Result, Store};

fn to_template(r: &Row<'_>) -> rusqlite::Result<ComposeTemplate> {
    Ok(ComposeTemplate { id: r.get(0)?, name: r.get(1)?, html: r.get(2)?, created_at: r.get(3)? })
}

impl Store {
    pub fn list_templates(&self) -> Result<Vec<ComposeTemplate>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT id, name, html, created_at FROM compose_templates ORDER BY id DESC")?;
        let rows = stmt.query_map([], to_template)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn create_template(&self, name: &str, html: &str) -> Result<ComposeTemplate> {
        let conn = self.conn.lock();
        conn.execute("INSERT INTO compose_templates (name, html) VALUES (?, ?)", params![name, html])?;
        Ok(conn.query_row(
            "SELECT id, name, html, created_at FROM compose_templates WHERE id = ?",
            [conn.last_insert_rowid()],
            to_template,
        )?)
    }

    pub fn rename_template(&self, id: i64, name: &str) -> Result<()> {
        self.conn.lock().execute("UPDATE compose_templates SET name = ? WHERE id = ?", params![name, id])?;
        Ok(())
    }

    pub fn delete_template(&self, id: i64) -> Result<()> {
        self.conn.lock().execute("DELETE FROM compose_templates WHERE id = ?", [id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::db::ensure_additive_tables;
    use crate::testutil::store;

    #[test]
    fn create_template_returns_the_stored_row() {
        let s = store();
        let row = s.create_template("Offerte", "<p>Beste</p>").unwrap();
        assert!(row.id > 0);
        assert_eq!(row.name, "Offerte");
        assert_eq!(row.html, "<p>Beste</p>");
        assert!(row.created_at > 0);
    }

    #[test]
    fn list_templates_returns_newest_first_and_is_empty_on_a_fresh_database() {
        let s = store();
        assert!(s.list_templates().unwrap().is_empty());
        let a = s.create_template("A", "<p>a</p>").unwrap();
        let b = s.create_template("B", "<p>b</p>").unwrap();
        let ids: Vec<_> = s.list_templates().unwrap().into_iter().map(|r| r.id).collect();
        assert_eq!(ids, [b.id, a.id]);
    }

    #[test]
    fn rename_template_changes_only_the_name() {
        let s = store();
        let row = s.create_template("Oud", "<p>x</p>").unwrap();
        s.rename_template(row.id, "Nieuw").unwrap();
        let stored = &s.list_templates().unwrap()[0];
        assert_eq!(stored.name, "Nieuw");
        assert_eq!(stored.html, "<p>x</p>");
    }

    #[test]
    fn delete_template_removes_the_row() {
        let s = store();
        let row = s.create_template("Weg", "<p>x</p>").unwrap();
        s.delete_template(row.id).unwrap();
        assert!(s.list_templates().unwrap().is_empty());
    }

    #[test]
    fn ensure_additive_tables_is_idempotent_and_keeps_existing_rows() {
        let s = store();
        s.create_template("Behouden", "<p>x</p>").unwrap();
        s.with_conn(|c| {
            ensure_additive_tables(c).unwrap();
            ensure_additive_tables(c).unwrap();
        });
        let names: Vec<_> = s.list_templates().unwrap().into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["Behouden"]);
    }
}
