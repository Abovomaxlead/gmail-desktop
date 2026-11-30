//! Core SQLite persistence for synced mail: the `threads` and `messages`
//! tables. Provides upserts for threads/messages, label-scoped listing and
//! counting (including the synthetic ARCHIVE and ALL views derived from label
//! union predicates), per-thread message lookup, label mutation, deletion, and
//! the inbox unread count — the main read/write surface the rest of the app's
//! mail views are built on.

use gn_core::settings::InboxType;
use gn_core::types::{AttachmentMeta, MessageRow, ThreadRow};
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};

use crate::{Result, Store, parse_string_list};

// The inbox-type sort floats a priority group to the top; the base order is
// always newest-first. STARRED/IMPORTANT presence is read from the label_ids
// JSON via json_each, matching label_predicate's approach.
fn sort_prefix(sort: InboxType) -> &'static str {
    match sort {
        InboxType::Unread => "unread DESC, ",
        InboxType::Starred => {
            "(EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = 'STARRED')) DESC, "
        }
        InboxType::Important => {
            "(EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = 'IMPORTANT')) DESC, "
        }
        InboxType::Default => "",
    }
}

pub(crate) const THREAD_COLS: &str = "id, snippet, subject, participants, last_message_at, unread, label_ids";
const MESSAGE_COLS: &str = "id, thread_id, from_addr, to_addrs, cc_addrs, subject, date, header_date, \
     message_id_header, references_header, body_html, body_text, attachments, label_ids";

pub(crate) fn to_thread(r: &Row<'_>) -> rusqlite::Result<ThreadRow> {
    Ok(ThreadRow {
        id: r.get(0)?,
        snippet: r.get(1)?,
        subject: r.get(2)?,
        participants: r.get(3)?,
        last_message_at: r.get(4)?,
        unread: r.get::<_, i64>(5)? == 1,
        label_ids: parse_string_list(&r.get::<_, String>(6)?),
    })
}

fn to_message(r: &Row<'_>) -> rusqlite::Result<MessageRow> {
    let attachments: String = r.get(12)?;
    Ok(MessageRow {
        id: r.get(0)?,
        thread_id: r.get(1)?,
        from: r.get(2)?,
        to: r.get(3)?,
        cc: r.get(4)?,
        subject: r.get(5)?,
        date: r.get(6)?,
        header_date: r.get(7)?,
        message_id_header: r.get(8)?,
        references_header: r.get(9)?,
        body_html: r.get(10)?,
        body_text: r.get(11)?,
        attachments: serde_json::from_str::<Vec<AttachmentMeta>>(&attachments).unwrap_or_default(),
        label_ids: parse_string_list(&r.get::<_, String>(13)?),
    })
}

// ARCHIVE is a synthetic view (no such Gmail label exists): a thread is
// "archived" when its label union carries none of INBOX/SPAM/TRASH/DRAFT
// *and* it isn't purely mail you sent — i.e. at least one message in the
// thread lacks the SENT label. That per-message check is why this can't be
// derived from the thread-level label union alone (which only tells you
// SENT is present *somewhere* in the thread, not that it's on every message).
const ARCHIVE_PREDICATE: &str = "
  NOT EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value IN ('INBOX','SPAM','TRASH','DRAFT'))
  AND EXISTS (
    SELECT 1 FROM messages
    WHERE messages.account_id = threads.account_id AND messages.thread_id = threads.id
      AND NOT EXISTS (SELECT 1 FROM json_each(messages.label_ids) WHERE json_each.value = 'SENT')
  )
";

/// SQL predicate for a view key; the plain-label case binds `label_id` to the
/// placeholder number `param_index`, and the other two bind nothing.
fn label_predicate(label_id: &str, param_index: usize) -> (String, Option<Value>) {
    match label_id {
        "ALL" => (
            "NOT EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value IN ('SPAM','TRASH'))"
                .to_string(),
            None,
        ),
        "ARCHIVE" => (ARCHIVE_PREDICATE.to_string(), None),
        _ => (
            format!("EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = ?{param_index})"),
            Some(Value::Text(label_id.to_string())),
        ),
    }
}

pub(crate) fn get_thread_on(conn: &Connection, account_id: i64, thread_id: &str) -> Result<Option<ThreadRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {THREAD_COLS} FROM threads WHERE account_id = ? AND id = ?"),
            params![account_id, thread_id],
            to_thread,
        )
        .optional()?)
}

pub(crate) fn count_threads_by_label_on(conn: &Connection, account_id: i64, label_id: &str) -> Result<u32> {
    let (sql, param) = label_predicate(label_id, 2);
    let mut args = vec![Value::Integer(account_id)];
    args.extend(param);
    let n: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM threads WHERE account_id = ?1 AND {sql}"),
        params_from_iter(args.iter()),
        |r| r.get(0),
    )?;
    Ok(n as u32)
}

pub(crate) fn inbox_unread_count_on(conn: &Connection, account_id: i64) -> Result<u32> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM threads
         WHERE account_id = ? AND unread = 1
           AND EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = 'INBOX')",
        [account_id],
        |r| r.get(0),
    )?;
    Ok(n as u32)
}

impl Store {
    pub fn upsert_thread(&self, account_id: i64, t: &ThreadRow) -> Result<()> {
        self.conn.lock().execute(
            &format!(
                "INSERT INTO threads (account_id, {THREAD_COLS})
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(account_id, id) DO UPDATE SET
                   snippet = excluded.snippet, subject = excluded.subject, participants = excluded.participants,
                   last_message_at = excluded.last_message_at, unread = excluded.unread, label_ids = excluded.label_ids"
            ),
            params![
                account_id,
                t.id,
                t.snippet,
                t.subject,
                t.participants,
                t.last_message_at,
                t.unread as i64,
                serde_json::to_string(&t.label_ids)?
            ],
        )?;
        Ok(())
    }

    /// Upserts all messages in one transaction.
    pub fn upsert_messages(&self, account_id: i64, msgs: &[MessageRow]) -> Result<()> {
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare(&format!(
                "INSERT INTO messages (account_id, {MESSAGE_COLS})
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(account_id, id) DO UPDATE SET
                   thread_id = excluded.thread_id, from_addr = excluded.from_addr, to_addrs = excluded.to_addrs,
                   cc_addrs = excluded.cc_addrs, subject = excluded.subject, date = excluded.date,
                   header_date = excluded.header_date,
                   message_id_header = excluded.message_id_header, references_header = excluded.references_header,
                   body_html = excluded.body_html, body_text = excluded.body_text, attachments = excluded.attachments,
                   label_ids = excluded.label_ids"
            ))?;
            for m in msgs {
                stmt.execute(params![
                    account_id,
                    m.id,
                    m.thread_id,
                    m.from,
                    m.to,
                    m.cc,
                    m.subject,
                    m.date,
                    m.header_date,
                    m.message_id_header,
                    m.references_header,
                    m.body_html,
                    m.body_text,
                    serde_json::to_string(&m.attachments)?,
                    serde_json::to_string(&m.label_ids)?,
                ])?;
            }
        }
        Ok(tx.commit()?)
    }

    /// Threads carrying `label_id` (or the synthetic `ALL` / `ARCHIVE` views),
    /// newest first with an id tiebreaker so offset paging is stable.
    pub fn list_threads_by_label(
        &self,
        account_id: i64,
        label_id: &str,
        limit: u32,
        offset: u32,
        sort: InboxType,
    ) -> Result<Vec<ThreadRow>> {
        let (sql, param) = label_predicate(label_id, 4);
        let mut args = vec![Value::Integer(account_id), Value::Integer(limit.into()), Value::Integer(offset.into())];
        args.extend(param);
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {THREAD_COLS} FROM threads
             WHERE account_id = ?1 AND {sql}
             ORDER BY {}last_message_at DESC, id DESC LIMIT ?2 OFFSET ?3",
            sort_prefix(sort)
        ))?;
        let rows = stmt.query_map(params_from_iter(args.iter()), to_thread)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn count_threads_by_label(&self, account_id: i64, label_id: &str) -> Result<u32> {
        count_threads_by_label_on(&self.conn.lock(), account_id, label_id)
    }

    /// The inbox, newest first.
    pub fn list_threads(&self, account_id: i64, limit: u32, offset: u32, sort: InboxType) -> Result<Vec<ThreadRow>> {
        self.list_threads_by_label(account_id, "INBOX", limit, offset, sort)
    }

    pub fn get_thread(&self, account_id: i64, thread_id: &str) -> Result<Option<ThreadRow>> {
        get_thread_on(&self.conn.lock(), account_id, thread_id)
    }

    /// A thread's messages, oldest first.
    pub fn get_messages(&self, account_id: i64, thread_id: &str) -> Result<Vec<MessageRow>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {MESSAGE_COLS} FROM messages WHERE account_id = ? AND thread_id = ? ORDER BY date ASC"
        ))?;
        let rows = stmt.query_map(params![account_id, thread_id], to_message)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn get_message_label_ids(&self, account_id: i64, message_id: &str) -> Result<Option<Vec<String>>> {
        let json: Option<String> = self
            .conn
            .lock()
            .query_row("SELECT label_ids FROM messages WHERE account_id = ? AND id = ?", params![account_id, message_id], |r| r.get(0))
            .optional()?;
        Ok(json.map(|j| parse_string_list(&j)))
    }

    /// Label ids of the thread a message belongs to. In-app label changes are
    /// written to `threads.label_ids` (see [`Store::set_thread_labels`]), while
    /// `messages.label_ids` only refreshes on a full Gmail message sync — so a
    /// freshly applied label lives here.
    pub fn get_thread_label_ids_for_message(&self, account_id: i64, message_id: &str) -> Result<Option<Vec<String>>> {
        let json: Option<String> = self
            .conn
            .lock()
            .query_row(
                "SELECT t.label_ids FROM messages m
                 JOIN threads t ON t.account_id = m.account_id AND t.id = m.thread_id
                 WHERE m.account_id = ? AND m.id = ?",
                params![account_id, message_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(json.map(|j| parse_string_list(&j)))
    }

    /// Adds then removes labels on a thread and re-derives `unread` from the
    /// UNREAD label. A missing thread is a no-op.
    pub fn set_thread_labels(&self, account_id: i64, thread_id: &str, add: &[String], remove: &[String]) -> Result<()> {
        let conn = self.conn.lock();
        let Some(t) = get_thread_on(&conn, account_id, thread_id)? else {
            return Ok(());
        };
        let mut labels = t.label_ids;
        for l in add {
            if !labels.contains(l) {
                labels.push(l.clone());
            }
        }
        labels.retain(|l| !remove.contains(l));
        let unread = labels.iter().any(|l| l == "UNREAD");
        conn.execute(
            "UPDATE threads SET label_ids = ?, unread = ? WHERE account_id = ? AND id = ?",
            params![serde_json::to_string(&labels)?, unread as i64, account_id, thread_id],
        )?;
        Ok(())
    }

    pub fn delete_thread_rows(&self, account_id: i64, thread_id: &str) -> Result<()> {
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction()?;
        tx.execute("DELETE FROM messages WHERE account_id = ? AND thread_id = ?", params![account_id, thread_id])?;
        tx.execute("DELETE FROM threads WHERE account_id = ? AND id = ?", params![account_id, thread_id])?;
        Ok(tx.commit()?)
    }

    /// Unread threads in the inbox.
    pub fn inbox_unread_count(&self, account_id: i64) -> Result<u32> {
        inbox_unread_count_on(&self.conn.lock(), account_id)
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    use gn_core::types::{MessageRow, ThreadRow};

    pub fn thread(id: &str, last_message_at: i64, unread: bool, labels: &[&str]) -> ThreadRow {
        ThreadRow {
            id: id.into(),
            snippet: "s".into(),
            subject: "subj".into(),
            participants: "p".into(),
            last_message_at,
            unread,
            label_ids: labels.iter().map(|s| s.to_string()).collect(),
        }
    }

    pub fn message(id: &str, thread_id: &str, labels: &[&str]) -> MessageRow {
        MessageRow {
            id: id.into(),
            thread_id: thread_id.into(),
            from: "someone@example.com".into(),
            to: "me@example.com".into(),
            cc: String::new(),
            subject: "subj".into(),
            date: 1,
            header_date: None,
            message_id_header: String::new(),
            references_header: String::new(),
            body_html: None,
            body_text: None,
            attachments: Vec::new(),
            label_ids: labels.iter().map(|s| s.to_string()).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use gn_core::settings::InboxType;
    use gn_core::types::AttachmentMeta;

    use super::fixtures::{message, thread};
    use crate::testutil::{store, store_with_account};

    fn ids(v: Vec<gn_core::types::ThreadRow>) -> Vec<String> {
        v.into_iter().map(|t| t.id).collect()
    }

    fn inbox(s: &crate::Store, a: i64, limit: u32, offset: u32) -> Vec<String> {
        ids(s.list_threads(a, limit, offset, InboxType::Default).unwrap())
    }

    fn by_label(s: &crate::Store, a: i64, label: &str, limit: u32, offset: u32) -> Vec<String> {
        ids(s.list_threads_by_label(a, label, limit, offset, InboxType::Default).unwrap())
    }

    #[test]
    fn upsert_and_list_threads_returns_inbox_threads_newest_first() {
        let (s, a) = store_with_account();
        s.upsert_thread(a, &thread("t-old", 100, false, &["INBOX"])).unwrap();
        s.upsert_thread(a, &thread("t-new", 200, false, &["INBOX"])).unwrap();
        s.upsert_thread(a, &thread("t-archived", 300, false, &["SENT"])).unwrap();
        assert_eq!(inbox(&s, a, 50, 0), ["t-new", "t-old"]);
    }

    #[test]
    fn upsert_thread_twice_keeps_one_row_with_updated_fields() {
        let (s, a) = store_with_account();
        let mut t = thread("t1", 1, false, &["INBOX"]);
        t.snippet = "first".into();
        s.upsert_thread(a, &t).unwrap();
        t.snippet = "second".into();
        t.unread = true;
        s.upsert_thread(a, &t).unwrap();
        let back = s.get_thread(a, "t1").unwrap().unwrap();
        assert_eq!(back.snippet, "second");
        assert!(back.unread);
        assert_eq!(inbox(&s, a, 50, 0).len(), 1);
    }

    #[test]
    fn messages_round_trip_through_the_store() {
        let (s, a) = store_with_account();
        s.upsert_thread(a, &thread("t1", 1, true, &["INBOX", "UNREAD"])).unwrap();
        let mut m1 = message("m1", "t1", &["INBOX"]);
        m1.date = 100;
        let mut m2 = message("m2", "t1", &["INBOX", "UNREAD"]);
        m2.date = 200;
        m2.header_date = Some(1_720_000_000_000);
        m2.body_html = Some("<p>Reply html</p>".into());
        m2.attachments = vec![AttachmentMeta {
            filename: "q3.pdf".into(),
            mime_type: "application/pdf".into(),
            size_bytes: 1234,
            attachment_id: "att-1".into(),
        }];
        // Insert newest first: the read order must still be oldest first.
        s.upsert_messages(a, &[m2.clone(), m1.clone()]).unwrap();
        let back = s.get_messages(a, "t1").unwrap();
        assert_eq!(back, vec![m1, m2]);
        assert_eq!(back[1].attachments[0].filename, "q3.pdf");
        assert_eq!(back[0].header_date, None);
    }

    #[test]
    fn upsert_messages_updates_an_existing_row() {
        let (s, a) = store_with_account();
        let mut m = message("m1", "t1", &["INBOX"]);
        s.upsert_messages(a, std::slice::from_ref(&m)).unwrap();
        m.body_text = Some("later".into());
        m.label_ids = vec!["SENT".into()];
        s.upsert_messages(a, std::slice::from_ref(&m)).unwrap();
        assert_eq!(s.get_messages(a, "t1").unwrap(), vec![m]);
        assert_eq!(s.get_message_label_ids(a, "m1").unwrap(), Some(vec!["SENT".to_string()]));
        assert_eq!(s.get_message_label_ids(a, "nope").unwrap(), None);
    }

    #[test]
    fn set_thread_labels_updates_labels_and_derives_unread() {
        let (s, a) = store_with_account();
        s.upsert_thread(a, &thread("t1", 1, true, &["INBOX", "UNREAD"])).unwrap();
        s.set_thread_labels(a, "t1", &[], &["UNREAD".into()]).unwrap();
        assert!(!s.get_thread(a, "t1").unwrap().unwrap().unread);
        s.set_thread_labels(a, "t1", &["UNREAD".into()], &[]).unwrap();
        assert!(s.get_thread(a, "t1").unwrap().unwrap().unread);
        s.set_thread_labels(a, "t1", &[], &["INBOX".into()]).unwrap();
        assert!(inbox(&s, a, 50, 0).is_empty()); // archived → out of inbox
        // Unknown thread is a no-op.
        s.set_thread_labels(a, "ghost", &["X".into()], &[]).unwrap();
    }

    #[test]
    fn thread_label_ids_for_message_follow_the_thread_row() {
        let (s, a) = store_with_account();
        s.upsert_thread(a, &thread("t1", 1, false, &["INBOX", "Label_1"])).unwrap();
        s.upsert_messages(a, &[message("m1", "t1", &["INBOX"])]).unwrap();
        assert_eq!(
            s.get_thread_label_ids_for_message(a, "m1").unwrap(),
            Some(vec!["INBOX".to_string(), "Label_1".to_string()])
        );
        assert_eq!(s.get_thread_label_ids_for_message(a, "ghost").unwrap(), None);
    }

    #[test]
    fn delete_thread_rows_removes_the_thread_and_its_messages() {
        let (s, a) = store_with_account();
        s.upsert_thread(a, &thread("t1", 1, false, &["INBOX"])).unwrap();
        s.upsert_messages(a, &[message("m1", "t1", &[]), message("m2", "t1", &[])]).unwrap();
        s.delete_thread_rows(a, "t1").unwrap();
        assert_eq!(s.get_thread(a, "t1").unwrap(), None);
        assert!(s.get_messages(a, "t1").unwrap().is_empty());
    }

    #[test]
    fn inbox_unread_count_counts_unread_inbox_threads_only() {
        let (s, a) = store_with_account();
        s.upsert_thread(a, &thread("t1", 1, true, &["INBOX", "UNREAD"])).unwrap();
        s.upsert_thread(a, &thread("t2", 1, false, &["INBOX"])).unwrap();
        s.upsert_thread(a, &thread("t3", 1, true, &["UNREAD"])).unwrap();
        assert_eq!(s.inbox_unread_count(a).unwrap(), 1);
    }

    #[test]
    fn accounts_are_isolated_from_each_other() {
        let (s, a) = store_with_account();
        let other = s.upsert_account("b@example.com", b"rt2").unwrap().id;
        s.upsert_thread(a, &thread("t1", 1, false, &["INBOX"])).unwrap();
        assert!(inbox(&s, other, 50, 0).is_empty());
    }

    #[test]
    fn archive_view_received_thread_with_no_inbox_spam_trash_draft_label_is_archived() {
        let (s, a) = store_with_account();
        s.upsert_thread(a, &thread("t1", 1, false, &[])).unwrap();
        s.upsert_messages(a, &[message("m1", "t1", &[])]).unwrap();
        assert_eq!(by_label(&s, a, "ARCHIVE", 50, 0), ["t1"]);
        assert_eq!(s.count_threads_by_label(a, "ARCHIVE").unwrap(), 1);
    }

    #[test]
    fn archive_view_a_thread_you_replied_to_is_archived() {
        let (s, a) = store_with_account();
        s.upsert_thread(a, &thread("t1", 1, false, &["SENT"])).unwrap();
        s.upsert_messages(a, &[message("m1", "t1", &[]), message("m2", "t1", &["SENT"])]).unwrap();
        assert_eq!(by_label(&s, a, "ARCHIVE", 50, 0), ["t1"]);
        assert_eq!(s.count_threads_by_label(a, "ARCHIVE").unwrap(), 1);
    }

    #[test]
    fn archive_view_excludes_a_sent_only_thread() {
        let (s, a) = store_with_account();
        s.upsert_thread(a, &thread("t1", 1, false, &["SENT"])).unwrap();
        s.upsert_messages(a, &[message("m1", "t1", &["SENT"])]).unwrap();
        assert!(by_label(&s, a, "ARCHIVE", 50, 0).is_empty());
        assert_eq!(s.count_threads_by_label(a, "ARCHIVE").unwrap(), 0);
    }

    #[test]
    fn archive_view_excludes_inboxed_spammed_trashed_and_draft_threads() {
        let (s, a) = store_with_account();
        for (tid, label) in [("t-inbox", "INBOX"), ("t-spam", "SPAM"), ("t-trash", "TRASH"), ("t-draft", "DRAFT")] {
            s.upsert_thread(a, &thread(tid, 1, false, &[label])).unwrap();
            let mlabels: &[&str] = if label == "DRAFT" { &["DRAFT"] } else { &[] };
            s.upsert_messages(a, &[message(&format!("m-{tid}"), tid, mlabels)]).unwrap();
        }
        assert!(by_label(&s, a, "ARCHIVE", 50, 0).is_empty());
        assert_eq!(s.count_threads_by_label(a, "ARCHIVE").unwrap(), 0);
    }

    #[test]
    fn count_threads_by_label_matches_list_for_a_plain_label() {
        let (s, a) = store_with_account();
        s.upsert_thread(a, &thread("t1", 1, false, &["SENT"])).unwrap();
        s.upsert_thread(a, &thread("t2", 1, false, &["INBOX"])).unwrap();
        assert_eq!(s.count_threads_by_label(a, "SENT").unwrap(), 1);
        assert_eq!(by_label(&s, a, "SENT", 50, 0), ["t1"]);
    }

    #[test]
    fn offset_windowing_is_stable_with_no_dup_or_skip_across_page_boundaries() {
        let (s, a) = store_with_account();
        for i in 1..=5 {
            s.upsert_thread(a, &thread(&format!("t{i}"), i, false, &["INBOX"])).unwrap();
        }
        let page0 = by_label(&s, a, "INBOX", 2, 0);
        let page1 = by_label(&s, a, "INBOX", 2, 2);
        let page2 = by_label(&s, a, "INBOX", 2, 4); // last partial page
        assert_eq!(page0, ["t5", "t4"]);
        assert_eq!(page1, ["t3", "t2"]);
        assert_eq!(page2, ["t1"]);
        let all: Vec<_> = [page0, page1, page2].concat();
        assert_eq!(all, by_label(&s, a, "INBOX", 50, 0));
    }

    #[test]
    fn offset_beyond_total_returns_empty_and_count_is_unaffected() {
        let (s, a) = store_with_account();
        s.upsert_thread(a, &thread("t1", 1, false, &["INBOX"])).unwrap();
        assert!(by_label(&s, a, "INBOX", 50, 50).is_empty());
        assert_eq!(s.count_threads_by_label(a, "INBOX").unwrap(), 1);
    }

    #[test]
    fn empty_view_lists_nothing_and_counts_zero() {
        let (s, a) = store_with_account();
        assert!(by_label(&s, a, "INBOX", 50, 0).is_empty());
        assert_eq!(s.count_threads_by_label(a, "INBOX").unwrap(), 0);
    }

    #[test]
    fn archive_pagination_total_matches_paginated_listing() {
        let (s, a) = store_with_account();
        for i in 1..=3 {
            s.upsert_thread(a, &thread(&format!("a{i}"), i, false, &[])).unwrap();
            s.upsert_messages(a, &[message(&format!("am{i}"), &format!("a{i}"), &[])]).unwrap();
        }
        assert_eq!(s.count_threads_by_label(a, "ARCHIVE").unwrap(), 3);
        assert_eq!(by_label(&s, a, "ARCHIVE", 2, 0), ["a3", "a2"]);
        assert_eq!(by_label(&s, a, "ARCHIVE", 2, 2), ["a1"]);
    }

    #[test]
    fn inbox_offset_works_too() {
        let (s, a) = store_with_account();
        for i in 1..=3 {
            s.upsert_thread(a, &thread(&format!("t{i}"), i, false, &["INBOX"])).unwrap();
        }
        assert_eq!(inbox(&s, a, 2, 2), ["t1"]);
    }

    #[test]
    fn offset_windowing_is_stable_when_several_threads_share_one_timestamp() {
        let (s, a) = store_with_account();
        for i in 1..=5 {
            s.upsert_thread(a, &thread(&format!("t{i}"), 100, false, &["INBOX"])).unwrap();
        }
        let mut union = [by_label(&s, a, "INBOX", 2, 0), by_label(&s, a, "INBOX", 2, 2), by_label(&s, a, "INBOX", 2, 4)].concat();
        assert_eq!(union.len(), 5);
        union.sort();
        assert_eq!(union, ["t1", "t2", "t3", "t4", "t5"]);
    }

    #[test]
    fn list_threads_floats_unread_starred_important_first_when_a_sort_is_requested() {
        let (s, a) = store_with_account();
        s.upsert_thread(a, &thread("t-read", 300, false, &["INBOX"])).unwrap();
        s.upsert_thread(a, &thread("t-unread", 100, true, &["INBOX"])).unwrap();
        s.upsert_thread(a, &thread("t-star", 200, false, &["INBOX", "STARRED"])).unwrap();
        s.upsert_thread(a, &thread("t-imp", 150, false, &["INBOX", "IMPORTANT"])).unwrap();
        let list = |sort| ids(s.list_threads(a, 50, 0, sort).unwrap());
        assert_eq!(list(InboxType::Default), ["t-read", "t-star", "t-imp", "t-unread"]);
        assert_eq!(list(InboxType::Unread), ["t-unread", "t-read", "t-star", "t-imp"]);
        assert_eq!(list(InboxType::Starred), ["t-star", "t-read", "t-imp", "t-unread"]);
        assert_eq!(list(InboxType::Important), ["t-imp", "t-read", "t-star", "t-unread"]);
    }

    #[test]
    fn all_view_excludes_spam_and_trash() {
        let s = store();
        let a = s.upsert_account("a@x.com", b"rt").unwrap().id;
        s.upsert_thread(a, &thread("t1", 1, false, &["INBOX"])).unwrap();
        s.upsert_thread(a, &thread("t2", 2, false, &["SPAM"])).unwrap();
        s.upsert_thread(a, &thread("t3", 3, false, &["TRASH"])).unwrap();
        assert_eq!(by_label(&s, a, "ALL", 50, 0), ["t1"]);
    }
}
