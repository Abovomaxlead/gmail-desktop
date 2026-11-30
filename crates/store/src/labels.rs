//! SQLite persistence for the `labels` table. `replace_labels` reconciles a
//! fresh Gmail labels sync (upserting names/type/color while preserving
//! locally-set visibility when Gmail omits it, and deleting labels no longer
//! present); `list_label_rows` returns labels with per-label total/unread
//! thread counts; `set_label_visibility` updates a label's list/message visibility.

use gn_core::types::{LabelListVisibility, LabelRow, LabelType, MessageListVisibility};
use rusqlite::params;

use crate::{Result, Store};

/// One label as returned by Gmail's `labels.list`, reduced to what the store keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelUpsert {
    pub id: String,
    pub name: String,
    pub kind: LabelType,
    /// The label's background color (`color.backgroundColor`), if any.
    pub color: Option<String>,
    /// `None` when Gmail omits the field: any stored value is kept.
    pub label_list_visibility: Option<LabelListVisibility>,
    pub message_list_visibility: Option<MessageListVisibility>,
}

fn norm_list(v: Option<&str>) -> LabelListVisibility {
    match v {
        Some("labelHide") => LabelListVisibility::Hide,
        Some("labelShowIfUnread") => LabelListVisibility::ShowIfUnread,
        _ => LabelListVisibility::Show,
    }
}

fn norm_msg(v: Option<&str>) -> MessageListVisibility {
    if v == Some("hide") { MessageListVisibility::Hide } else { MessageListVisibility::Show }
}

impl Store {
    /// Reconciles the account's labels with a fresh Gmail list: upsert every
    /// entry, delete the ones no longer present.
    pub fn replace_labels(&self, account_id: i64, labels: &[LabelUpsert]) -> Result<()> {
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction()?;
        {
            // COALESCE keeps any locally-set visibility when Gmail omits the field on a
            // later sync (Gmail only returns non-default visibility for some labels).
            let mut upsert = tx.prepare(
                "INSERT INTO labels (account_id, id, name, type, color, label_list_visibility, message_list_visibility)
                 VALUES (?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(account_id, id) DO UPDATE SET
                   name = excluded.name,
                   type = excluded.type,
                   color = excluded.color,
                   label_list_visibility = COALESCE(excluded.label_list_visibility, labels.label_list_visibility),
                   message_list_visibility = COALESCE(excluded.message_list_visibility, labels.message_list_visibility)",
            )?;
            for l in labels {
                upsert.execute(params![
                    account_id,
                    l.id,
                    l.name,
                    match l.kind {
                        LabelType::System => "system",
                        LabelType::User => "user",
                    },
                    l.color,
                    l.label_list_visibility.map(|v| v.as_api_str()),
                    l.message_list_visibility.map(|v| v.as_api_str()),
                ])?;
            }
        }
        let keep = serde_json::to_string(&labels.iter().map(|l| l.id.as_str()).collect::<Vec<_>>())?;
        tx.execute(
            "DELETE FROM labels WHERE account_id = ? AND id NOT IN (SELECT value FROM json_each(?))",
            params![account_id, keep],
        )?;
        Ok(tx.commit()?)
    }

    pub fn set_label_visibility(
        &self,
        account_id: i64,
        label_id: &str,
        label_list: LabelListVisibility,
        message_list: MessageListVisibility,
    ) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE labels SET label_list_visibility = ?, message_list_visibility = ? WHERE account_id = ? AND id = ?",
            params![label_list.as_api_str(), message_list.as_api_str(), account_id, label_id],
        )?;
        Ok(())
    }

    /// The account's labels (user labels first, then by name) with the total
    /// (non-trash) and unread thread counts carrying each.
    pub fn list_label_rows(&self, account_id: i64) -> Result<Vec<LabelRow>> {
        let conn = self.conn.lock();
        type Raw = (String, String, String, Option<String>, Option<String>, Option<String>);
        let rows: Vec<Raw> = {
            let mut stmt = conn.prepare(
                "SELECT id, name, type, color, label_list_visibility, message_list_visibility
                 FROM labels WHERE account_id = ? ORDER BY type DESC, name",
            )?;
            stmt.query_map([account_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
                .collect::<rusqlite::Result<_>>()?
        };
        let mut count_stmt = conn.prepare(
            "SELECT
               COUNT(*) AS n,
               COALESCE(SUM(CASE WHEN threads.unread = 1 THEN 1 ELSE 0 END), 0) AS u
             FROM threads
             WHERE account_id = ?
               AND EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = ?)
               AND NOT EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = 'TRASH')",
        )?;
        let mut out = Vec::with_capacity(rows.len());
        for (id, name, kind, color, list_vis, msg_vis) in rows {
            let (n, u): (i64, i64) = count_stmt.query_row(params![account_id, id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            out.push(LabelRow {
                id,
                name,
                kind: if kind == "system" { LabelType::System } else { LabelType::User },
                color,
                count: n as u32,
                unread_count: u as u32,
                label_list_visibility: norm_list(list_vis.as_deref()),
                message_list_visibility: norm_msg(msg_vis.as_deref()),
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use gn_core::settings::InboxType;
    use gn_core::types::{LabelListVisibility as L, LabelType, MessageListVisibility as M};

    use super::LabelUpsert;
    use crate::testutil::store_with_account;
    use crate::threads::fixtures::thread;

    fn label(id: &str, name: &str) -> LabelUpsert {
        LabelUpsert {
            id: id.into(),
            name: name.into(),
            kind: LabelType::User,
            color: None,
            label_list_visibility: None,
            message_list_visibility: None,
        }
    }

    #[test]
    fn replace_labels_upserts_updates_and_removes_labels() {
        let (s, a) = store_with_account();
        s.replace_labels(
            a,
            &[LabelUpsert { color: Some("#fb4c2f".into()), ..label("Label_1", "Clients") }, label("Label_2", "Old")],
        )
        .unwrap();
        s.replace_labels(a, &[label("Label_1", "Clients/Acme")]).unwrap();
        let rows = s.list_label_rows(a).unwrap();
        assert_eq!(rows.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), ["Label_1"]);
        assert_eq!(rows[0].name, "Clients/Acme");
        assert_eq!(rows[0].color, None);
    }

    #[test]
    fn label_counts_are_total_threads_with_that_label_not_in_trash() {
        let (s, a) = store_with_account();
        s.replace_labels(a, &[label("Label_1", "Clients")]).unwrap();
        s.upsert_thread(a, &thread("t1", 1, true, &["INBOX", "Label_1"])).unwrap();
        s.upsert_thread(a, &thread("t2", 2, false, &["Label_1"])).unwrap();
        s.upsert_thread(a, &thread("t3", 3, false, &["TRASH", "Label_1"])).unwrap();
        s.upsert_thread(a, &thread("t4", 4, false, &["TRASH"])).unwrap();
        let count = s.list_label_rows(a).unwrap().into_iter().find(|l| l.id == "Label_1").unwrap().count;
        assert_eq!(count, 2); // t1 unread + t2 read count, trashed t3 is excluded
        let sorted = |label: &str| {
            let mut ids: Vec<_> = s
                .list_threads_by_label(a, label, 50, 0, InboxType::Default)
                .unwrap()
                .into_iter()
                .map(|t| t.id)
                .collect();
            ids.sort();
            ids
        };
        assert_eq!(sorted("Label_1"), ["t1", "t2", "t3"]);
        assert_eq!(sorted("ALL"), ["t1", "t2"]); // TRASH excluded
        assert_eq!(sorted("TRASH"), ["t3", "t4"]);
    }

    #[test]
    fn visibility_defaults_to_show_when_gmail_omits_the_fields() {
        let (s, a) = store_with_account();
        s.replace_labels(a, &[label("L1", "Work")]).unwrap();
        let row = &s.list_label_rows(a).unwrap()[0];
        assert_eq!(row.label_list_visibility, L::Show);
        assert_eq!(row.message_list_visibility, M::Show);
    }

    #[test]
    fn visibility_coming_from_gmail_is_persisted() {
        let (s, a) = store_with_account();
        s.replace_labels(
            a,
            &[LabelUpsert {
                label_list_visibility: Some(L::Hide),
                message_list_visibility: Some(M::Hide),
                ..label("L1", "Work")
            }],
        )
        .unwrap();
        let row = &s.list_label_rows(a).unwrap()[0];
        assert_eq!(row.label_list_visibility, L::Hide);
        assert_eq!(row.message_list_visibility, M::Hide);
    }

    #[test]
    fn set_label_visibility_updates_a_single_label_without_a_resync() {
        let (s, a) = store_with_account();
        s.replace_labels(a, &[label("L1", "Work")]).unwrap();
        s.set_label_visibility(a, "L1", L::ShowIfUnread, M::Hide).unwrap();
        let row = &s.list_label_rows(a).unwrap()[0];
        assert_eq!(row.label_list_visibility, L::ShowIfUnread);
        assert_eq!(row.message_list_visibility, M::Hide);
    }

    #[test]
    fn replace_labels_preserves_locally_set_visibility_on_resync() {
        let (s, a) = store_with_account();
        s.replace_labels(a, &[label("L1", "Work")]).unwrap();
        s.set_label_visibility(a, "L1", L::Hide, M::Hide).unwrap();
        s.replace_labels(a, &[label("L1", "Work")]).unwrap();
        assert_eq!(s.list_label_rows(a).unwrap()[0].label_list_visibility, L::Hide);
    }

    #[test]
    fn unread_count_comes_from_unread_threads_carrying_the_label() {
        let (s, a) = store_with_account();
        s.replace_labels(a, &[label("L1", "Work")]).unwrap();
        s.with_conn(|c| {
            c.execute("INSERT INTO threads (account_id, id, unread, label_ids) VALUES (?, 't1', 1, '[\"L1\"]')", [a]).unwrap();
            c.execute("INSERT INTO threads (account_id, id, unread, label_ids) VALUES (?, 't2', 0, '[\"L1\"]')", [a]).unwrap();
        });
        let row = &s.list_label_rows(a).unwrap()[0];
        assert_eq!((row.count, row.unread_count), (2, 1));
    }

    #[test]
    fn user_labels_sort_before_system_labels_then_by_name() {
        let (s, a) = store_with_account();
        s.replace_labels(
            a,
            &[
                LabelUpsert { kind: LabelType::System, ..label("INBOX", "INBOX") },
                label("L2", "Beta"),
                label("L1", "Alpha"),
            ],
        )
        .unwrap();
        let names: Vec<_> = s.list_label_rows(a).unwrap().into_iter().map(|l| l.name).collect();
        assert_eq!(names, ["Alpha", "Beta", "INBOX"]);
    }
}
