//! Aggregates the per-account sidebar view counts (inbox unread, starred,
//! important, snoozed, sent, drafts, archive, spam, trash, all mail, and the
//! category views) by composing queries from threads.rs, snoozes.rs and
//! drafts.rs into a single `ViewCounts` result.

use gn_core::types::ViewCounts;

use crate::drafts::count_drafts_on;
use crate::snoozes::count_snoozes_on;
use crate::threads::{count_threads_by_label_on, inbox_unread_count_on};
use crate::{Result, Store};

impl Store {
    /// Scoped to a single account and drives the sidebar's per-view trailing
    /// counts. `inbox` is unread-in-inbox; every other view is a total thread
    /// count in that view.
    pub fn get_view_counts(&self, account_id: i64) -> Result<ViewCounts> {
        let conn = self.conn.lock();
        let n = |label: &str| count_threads_by_label_on(&conn, account_id, label);
        Ok(ViewCounts {
            inbox: inbox_unread_count_on(&conn, account_id)?,
            starred: n("STARRED")?,
            important: n("IMPORTANT")?,
            snoozed: count_snoozes_on(&conn, account_id)?,
            sent: n("SENT")?,
            drafts: count_drafts_on(&conn, account_id)?,
            archive: n("ARCHIVE")?,
            spam: n("SPAM")?,
            trash: n("TRASH")?,
            allmail: n("ALL")?,
            social: n("CATEGORY_SOCIAL")?,
            updates: n("CATEGORY_UPDATES")?,
            forums: n("CATEGORY_FORUMS")?,
            promotions: n("CATEGORY_PROMOTIONS")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use gn_core::types::{ComposePayload, DraftRow, ViewCounts};

    use crate::testutil::{store, store_with_account};
    use crate::threads::fixtures::{message, thread};

    #[test]
    fn inbox_is_unread_in_inbox_other_views_are_total_thread_counts() {
        let (s, a) = store_with_account();
        let t = |id: &str, unread: bool, labels: &[&str]| s.upsert_thread(a, &thread(id, 1, unread, labels)).unwrap();

        t("t-inbox-unread", true, &["INBOX", "UNREAD"]);
        t("t-inbox-read", false, &["INBOX"]);
        t("t-star-1", false, &["INBOX", "STARRED"]);
        t("t-star-2", false, &["STARRED"]);
        t("t-sent", false, &["SENT"]);
        s.upsert_messages(a, &[message("m-sent", "t-sent", &["SENT"])]).unwrap();
        t("t-spam", false, &["SPAM"]);
        t("t-trash-1", false, &["TRASH"]);
        t("t-trash-2", false, &["TRASH"]);
        t("t-archive", false, &[]);
        s.upsert_messages(a, &[message("m-archive", "t-archive", &[])]).unwrap();
        t("t-social", false, &["INBOX", "CATEGORY_SOCIAL"]);
        t("t-updates", false, &["CATEGORY_UPDATES"]);
        t("t-promo", false, &["INBOX", "CATEGORY_PROMOTIONS"]);
        t("t-imp1", false, &["INBOX", "IMPORTANT"]);
        t("t-imp2", false, &["IMPORTANT"]);

        s.add_snooze(a, "t-inbox-unread", 1000).unwrap();
        s.add_snooze(a, "t-inbox-read", 2000).unwrap();
        for (i, id) in ["d1", "d2", "d3"].into_iter().enumerate() {
            let payload = ComposePayload { from: "me@x.com".into(), to: vec!["bob@y.com".into()], ..Default::default() };
            s.upsert_draft_row(a, &DraftRow { draft_id: id.into(), payload, updated_at: i as i64 }).unwrap();
        }

        assert_eq!(
            s.get_view_counts(a).unwrap(),
            ViewCounts {
                inbox: 1,
                starred: 2,
                important: 2,
                snoozed: 2,
                sent: 1,
                drafts: 3,
                archive: 1,
                spam: 1,
                trash: 2,
                allmail: 11,
                social: 1,
                updates: 1,
                forums: 0,
                promotions: 1,
            }
        );
    }

    #[test]
    fn view_counts_are_isolated_per_account() {
        let s = store();
        let a = s.upsert_account("a@example.com", b"rt").unwrap().id;
        let b = s.upsert_account("b@example.com", b"rt2").unwrap().id;
        s.upsert_thread(a, &thread("t1", 1, false, &["SENT"])).unwrap();
        assert_eq!(s.get_view_counts(b).unwrap().sent, 0);
        assert_eq!(s.get_view_counts(a).unwrap().sent, 1);
    }
}
