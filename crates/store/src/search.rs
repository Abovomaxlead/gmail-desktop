//! Local full-text thread search over the SQLite store. Translates a parsed
//! search query (free-text terms with OR/negation, from/to/cc/subject, label
//! and `in:` scope, filename, unread/read/starred/important/muted flags,
//! has-attachment and a date range) into a query against the `messages_fts`
//! FTS5 index joined with threads/messages, returning matching `ThreadRow`s
//! ordered by most recent activity.

use gn_core::search::{ParsedQuery, QueryScope};
use gn_core::types::ThreadRow;
use rusqlite::params_from_iter;
use rusqlite::types::Value;

use crate::threads::get_thread_on;
use crate::{Result, Store};

fn quote(v: &str) -> String {
    format!("\"{}\"", v.replace('"', ""))
}

fn non_empty(v: &Option<String>) -> Option<&str> {
    v.as_deref().filter(|s| !s.is_empty())
}

// FTS5 columns: subject, from_addr, to_addrs, body. `cc` and attachment
// filenames are not indexed, so those two filters run as SQL LIKEs instead.
fn fts_expr(pq: &ParsedQuery) -> String {
    // Free text: ALL terms by default, ANY of them when the query used `OR`.
    let terms: Vec<String> = pq.text.iter().map(|t| quote(t)).collect();
    let text_expr = if terms.len() > 1 && pq.any_text { format!("({})", terms.join(" OR ")) } else { terms.join(" ") };

    let mut parts: Vec<String> = Vec::new();
    if !text_expr.is_empty() {
        parts.push(text_expr);
    }
    if let Some(v) = non_empty(&pq.from) {
        parts.push(format!("from_addr:{}", quote(v)));
    }
    if let Some(v) = non_empty(&pq.to) {
        parts.push(format!("to_addrs:{}", quote(v)));
    }
    if let Some(v) = non_empty(&pq.subject) {
        parts.push(format!("subject:{}", quote(v)));
    }
    let mut expr = parts.join(" ");
    // FTS5 NOT needs something on its left, so an exclude-only query has to match
    // everything first. Nothing to exclude from an empty expression, so skip it.
    if !expr.is_empty() && !pq.not_text.is_empty() {
        let excluded: Vec<String> = pq.not_text.iter().map(|t| quote(t)).collect();
        expr.push_str(&format!(" NOT ({})", excluded.join(" OR ")));
    }
    expr
}

// Which label an `in:` scope pins the search to. `Anywhere` deliberately maps
// to None: it is how a search reaches spam and trash.
fn scope_label(scope: Option<QueryScope>) -> Option<&'static str> {
    match scope {
        Some(QueryScope::Inbox) => Some("INBOX"),
        Some(QueryScope::Spam) => Some("SPAM"),
        Some(QueryScope::Trash) => Some("TRASH"),
        Some(QueryScope::Anywhere) | None => None,
    }
}

/// Positional-parameter collector: `add` binds a value and returns its `?N` placeholder.
#[derive(Default)]
struct Binds(Vec<Value>);

impl Binds {
    fn add(&mut self, v: impl Into<Value>) -> String {
        self.0.push(v.into());
        format!("?{}", self.0.len())
    }
}

fn has_label(placeholder: &str) -> String {
    format!("EXISTS (SELECT 1 FROM json_each(t.label_ids) WHERE json_each.value = {placeholder})")
}

impl Store {
    /// Threads of the account matching the parsed query, newest first.
    pub fn search_threads(&self, account_id: i64, pq: &ParsedQuery, limit: u32) -> Result<Vec<ThreadRow>> {
        let fts = fts_expr(pq);
        let cc = non_empty(&pq.cc);
        let filename = non_empty(&pq.filename);
        // The messages table is needed for anything message-scoped: FTS matches,
        // attachments, cc, and filenames all live there rather than on the thread.
        let need_messages = !fts.is_empty() || pq.has_attachment == Some(true) || cc.is_some() || filename.is_some();

        let mut b = Binds::default();
        let account = b.add(account_id);
        let mut wh: Vec<String> = vec![format!("t.account_id = {account}")];

        if !fts.is_empty() {
            wh.push(format!("f.messages_fts MATCH {}", b.add(fts.clone())));
        }
        if pq.has_attachment == Some(true) {
            wh.push("json_array_length(m.attachments) > 0".to_string());
        }
        if let Some(cc) = cc {
            wh.push(format!("m.cc_addrs LIKE {}", b.add(format!("%{cc}%"))));
        }
        if let Some(name) = filename {
            // attachments is a JSON array of {filename, mimeType, ...}; match any entry.
            wh.push(format!(
                "EXISTS (SELECT 1 FROM json_each(m.attachments)
                         WHERE json_extract(json_each.value, '$.filename') LIKE {})",
                b.add(format!("%{name}%"))
            ));
        }
        match pq.unread {
            Some(true) => wh.push("t.unread = 1".to_string()),
            Some(false) => wh.push("t.unread = 0".to_string()),
            None => {}
        }
        for (flag, label) in [(pq.starred, "STARRED"), (pq.important, "IMPORTANT"), (pq.muted, "MUTE")] {
            if flag == Some(true) {
                wh.push(has_label(&b.add(label.to_string())));
            }
        }
        if let Some(label) = non_empty(&pq.label) {
            wh.push(has_label(&b.add(label.to_string())));
        }
        if let Some(label) = scope_label(pq.scope) {
            wh.push(has_label(&b.add(label.to_string())));
        }
        if let Some(label) = non_empty(&pq.not_label) {
            wh.push(format!("NOT {}", has_label(&b.add(label.to_string()))));
        }
        if let Some(after) = pq.after {
            wh.push(format!("t.last_message_at >= {}", b.add(after)));
        }
        if let Some(before) = pq.before {
            wh.push(format!("t.last_message_at < {}", b.add(before)));
        }
        let limit = b.add(i64::from(limit));

        let source = if need_messages {
            format!(
                "{}
                 JOIN threads t ON t.account_id = m.account_id AND t.id = m.thread_id",
                if fts.is_empty() { "messages m" } else { "messages_fts f JOIN messages m ON m.rowid = f.rowid" }
            )
        } else {
            "threads t".to_string()
        };
        let sql = format!(
            "SELECT DISTINCT t.id FROM {source} WHERE {} ORDER BY t.last_message_at DESC LIMIT {limit}",
            wh.join(" AND ")
        );

        let conn = self.conn.lock();
        let ids = {
            let mut stmt = conn.prepare(&sql)?;
            stmt.query_map(params_from_iter(b.0.iter()), |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(t) = get_thread_on(&conn, account_id, &id)? {
                out.push(t);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use gn_core::search::parse_query;
    use gn_core::types::{AttachmentMeta, MessageRow, ThreadRow};

    use crate::Store;
    use crate::testutil::store;

    const DAY: i64 = 86_400_000;

    fn thread(id: &str, subject: &str, at: i64, unread: bool, labels: &[&str]) -> ThreadRow {
        ThreadRow {
            id: id.into(),
            snippet: String::new(),
            subject: subject.into(),
            participants: String::new(),
            last_message_at: at,
            unread,
            label_ids: labels.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[allow(clippy::too_many_arguments)] // a terse fixture builder, only used below
    fn msg(id: &str, thread_id: &str, from: &str, cc: &str, subject: &str, date: i64, body: &str, attachments: Vec<AttachmentMeta>, labels: &[&str]) -> MessageRow {
        MessageRow {
            id: id.into(),
            thread_id: thread_id.into(),
            from: from.into(),
            to: "me@x.com".into(),
            cc: cc.into(),
            subject: subject.into(),
            date,
            header_date: None,
            message_id_header: String::new(),
            references_header: String::new(),
            body_html: None,
            body_text: Some(body.into()),
            attachments,
            label_ids: labels.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn att(filename: &str, mime: &str, id: &str) -> AttachmentMeta {
        AttachmentMeta { filename: filename.into(), mime_type: mime.into(), size_bytes: 1, attachment_id: id.into() }
    }

    fn seed(s: &Store, a: i64) {
        s.upsert_thread(a, &thread("t1", "Budget Q3", 2000, true, &["INBOX", "Label_7"])).unwrap();
        s.upsert_messages(a, &[msg("m1", "t1", "Bob <bob@x.com>", "", "Budget Q3", 2000, "the budget spreadsheet is attached", vec![att("b.xlsx", "x", "a1")], &["INBOX"])]).unwrap();
        s.upsert_thread(a, &thread("t2", "Lunch", 3000, false, &["INBOX"])).unwrap();
        s.upsert_messages(a, &[msg("m2", "t2", "Ann <ann@x.com>", "", "Lunch", 3000, "lunch tomorrow?", vec![], &["INBOX"])]).unwrap();
    }

    fn extended() -> (Store, i64) {
        let s = store();
        let a = s.upsert_account("a@x.com", b"rt").unwrap().id;
        seed(&s, a);
        // A third thread: read, starred, important, muted, cc'd, spam-labelled.
        s.upsert_thread(a, &thread("t3", "Special offer", 4000, false, &["SPAM", "STARRED", "IMPORTANT", "MUTE"])).unwrap();
        s.upsert_messages(
            a,
            &[msg("m3", "t3", "Spam <spam@x.com>", "Ada <ada@x.com>", "Special offer", 4000, "a special offer for you", vec![att("flyer.pdf", "application/pdf", "a2")], &["SPAM"])],
        )
        .unwrap();
        (s, a)
    }

    fn q(s: &Store, a: i64, query: &str) -> Vec<String> {
        s.search_threads(a, &parse_query(query, 0, None), 50).unwrap().into_iter().map(|t| t.id).collect()
    }

    #[test]
    fn body_text_matches_newest_first_scoped_to_account() {
        let s = store();
        let a = s.upsert_account("a@x.com", b"rt").unwrap().id;
        let other = s.upsert_account("b@x.com", b"rt").unwrap().id;
        seed(&s, a);
        assert_eq!(q(&s, a, "budget"), ["t1"]);
        assert!(q(&s, other, "budget").is_empty());
    }

    #[test]
    fn from_unread_has_attachment_label_and_date_filters_compose() {
        let s = store();
        let a = s.upsert_account("a@x.com", b"rt").unwrap().id;
        seed(&s, a);
        assert_eq!(q(&s, a, "from:bob@x.com"), ["t1"]);
        assert_eq!(q(&s, a, "is:unread"), ["t1"]);
        assert_eq!(q(&s, a, "has:attachment"), ["t1"]);
        assert_eq!(q(&s, a, "label:Label_7"), ["t1"]);
        assert!(q(&s, a, "before:1970/01/01").is_empty()); // epoch-ms boundary
        assert!(q(&s, a, "lunch budget").is_empty()); // AND semantics
    }

    #[test]
    fn is_read_matches_only_read_threads() {
        let (s, a) = extended();
        assert_eq!(q(&s, a, "is:read"), ["t3", "t2"]);
    }

    #[test]
    fn starred_important_and_muted_filter_on_their_labels() {
        let (s, a) = extended();
        for query in ["is:starred", "is:important", "is:muted"] {
            assert_eq!(q(&s, a, query), ["t3"], "{query}");
        }
    }

    #[test]
    fn cc_matches_a_carbon_copied_address() {
        let (s, a) = extended();
        assert_eq!(q(&s, a, "cc:ada@x.com"), ["t3"]);
        assert!(q(&s, a, "cc:nobody@x.com").is_empty());
    }

    #[test]
    fn filename_matches_an_attachment_by_name_fragment() {
        let (s, a) = extended();
        assert_eq!(q(&s, a, "filename:flyer"), ["t3"]);
        assert_eq!(q(&s, a, "filename:.xlsx"), ["t1"]);
    }

    #[test]
    fn in_spam_reaches_spam_while_in_inbox_excludes_it() {
        let (s, a) = extended();
        assert_eq!(q(&s, a, "in:spam"), ["t3"]);
        assert_eq!(q(&s, a, "in:inbox"), ["t2", "t1"]);
    }

    #[test]
    fn in_anywhere_does_not_restrict() {
        let (s, a) = extended();
        assert_eq!(q(&s, a, "in:anywhere"), ["t3", "t2", "t1"]);
    }

    #[test]
    fn a_negated_label_excludes_its_threads() {
        let (s, a) = extended();
        assert_eq!(q(&s, a, "-label:SPAM"), ["t2", "t1"]);
    }

    #[test]
    fn or_matches_either_term_where_and_matches_neither() {
        let (s, a) = extended();
        assert_eq!(q(&s, a, "lunch OR budget"), ["t2", "t1"]);
        assert!(q(&s, a, "lunch budget").is_empty());
    }

    #[test]
    fn an_excluded_term_removes_an_otherwise_matching_thread() {
        let (s, a) = extended();
        assert_eq!(q(&s, a, "offer"), ["t3"]);
        assert!(q(&s, a, "offer -special").is_empty());
    }

    #[test]
    fn relative_ages_filter_on_the_thread_timestamp() {
        let (s, a) = extended();
        // Everything in the fixture sits at epoch+seconds, so "newer than a day"
        // from a now of two days past the epoch excludes it all.
        let at = |query: &str| {
            s.search_threads(a, &parse_query(query, DAY * 2, None), 50).unwrap().into_iter().map(|t| t.id).collect::<Vec<_>>()
        };
        assert!(at("newer_than:1d").is_empty());
        assert_eq!(at("older_than:1d"), ["t3", "t2", "t1"]);
    }

    #[test]
    fn quotes_in_terms_cannot_break_the_fts_expression_and_limit_applies() {
        let (s, a) = extended();
        assert!(q(&s, a, "\"unbalanced").len() <= 3); // must not be an FTS syntax error
        let limited = s.search_threads(a, &parse_query("in:anywhere", 0, None), 2).unwrap();
        assert_eq!(limited.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t3", "t2"]);
    }
}
