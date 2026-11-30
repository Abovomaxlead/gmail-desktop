//! Thread list fetch/refresh helpers: pull the inbox (metadata-only, reconciling
//! local INBOX membership against threads no longer present in the fetched
//! window), refresh an arbitrary label's thread view, and fetch a single
//! thread's full content (with message bodies) when opened.

use std::collections::HashSet;

use gn_core::settings::InboxType;
use gn_core::types::THREADS_PAGE_SIZE;
use gn_google::gmail::client::ThreadListOptions;
use gn_google::gmail::mapping::map_thread;
use gn_store::Store;

use crate::{GmailApi, Notify, Result};

/// Threads fetched per inbox refresh. Equals the store's default listing limit
/// ([`THREADS_PAGE_SIZE`]) so the reconcile below covers the same window.
pub const INBOX_PAGE_SIZE: u32 = 50;

/// Metadata-format responses carry no bodies, so `refresh_inbox` only writes
/// thread rows — message rows (with bodies) are only written by [`open_thread`].
pub fn refresh_inbox(store: &Store, account_id: i64, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    let stubs = client.list_inbox_threads(INBOX_PAGE_SIZE)?;
    for stub in &stubs {
        let (thread, _) = map_thread(&client.get_thread_metadata(&stub.id)?);
        store.upsert_thread(account_id, &thread)?;
    }
    // Reconcile: drop the local INBOX label for threads archived/trashed on another
    // device that no longer show up in the fetch. The default listing limit
    // matches INBOX_PAGE_SIZE, so this covers the same window the fetch does.
    let fetched: HashSet<&str> = stubs.iter().map(|s| s.id.as_str()).collect();
    for t in store.list_threads(account_id, THREADS_PAGE_SIZE, 0, InboxType::Default)? {
        if !fetched.contains(t.id.as_str()) {
            store.set_thread_labels(account_id, &t.id, &[], &["INBOX".to_owned()])?;
        }
    }
    store.with_conn(|c| {
        c.execute(
            "INSERT INTO sync_state (account_id, inbox_fetched_at) VALUES (?, unixepoch())
             ON CONFLICT(account_id) DO UPDATE SET inbox_fetched_at = unixepoch()",
            [account_id],
        )
    })?;
    notify();
    Ok(())
}

/// Refreshes an arbitrary label's view: the 50 newest threads carrying it.
pub fn refresh_label_view(
    store: &Store,
    account_id: i64,
    label_id: &str,
    client: &dyn GmailApi,
    notify: Notify<'_>,
) -> Result<()> {
    let page = client.list_thread_stubs(&ThreadListOptions {
        label_ids: vec![label_id.to_owned()],
        max_results: Some(50),
        ..Default::default()
    })?;
    for stub in &page.threads {
        let (thread, _) = map_thread(&client.get_thread_metadata(&stub.id)?);
        store.upsert_thread(account_id, &thread)?;
    }
    notify();
    Ok(())
}

/// Fetches a thread with full bodies and stores thread + messages.
pub fn open_thread(store: &Store, account_id: i64, thread_id: &str, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    let (thread, messages) = map_thread(&client.get_thread_full(thread_id)?);
    store.upsert_thread(account_id, &thread)?;
    store.upsert_messages(account_id, &messages)?;
    notify();
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gn_google::GoogleResult;
    use gn_google::gmail::api_types::{GmailApiThread, GmailThreadStub};

    use super::*;
    use crate::testutil::{account, store, thread, thread_full, thread_metadata};

    struct Fetcher;

    impl GmailApi for Fetcher {
        fn list_inbox_threads(&self, _max: u32) -> GoogleResult<Vec<GmailThreadStub>> {
            Ok(vec![GmailThreadStub { id: "t1".into(), snippet: Some("First message".into()) }])
        }
        fn get_thread_metadata(&self, _id: &str) -> GoogleResult<GmailApiThread> {
            Ok(thread_metadata())
        }
        fn get_thread_full(&self, _id: &str) -> GoogleResult<GmailApiThread> {
            Ok(thread_full())
        }
    }

    #[test]
    fn refresh_inbox_upserts_thread_rows_and_notifies() {
        let s = store();
        let a = account(&s, "a@example.com");
        let notified = Cell::new(0);
        refresh_inbox(&s, a, &Fetcher, &|| notified.set(notified.get() + 1)).unwrap();
        let threads = s.list_threads(a, 50, 0, InboxType::Default).unwrap();
        assert_eq!(threads.len(), 1);
        assert_eq!(threads[0].subject, "Quarterly numbers");
        assert_eq!(notified.get(), 1);
        let fetched_at: i64 = s
            .with_conn(|c| c.query_row("SELECT inbox_fetched_at FROM sync_state WHERE account_id = ?", [a], |r| r.get(0)))
            .unwrap();
        assert!(fetched_at > 0);
    }

    #[test]
    fn refresh_inbox_reconciles_ghost_threads_no_longer_in_the_fetched_set() {
        let s = store();
        let a = account(&s, "a@example.com");
        let mut ghost = thread("t-gone", 1, false, &["INBOX"]);
        ghost.snippet = "stale".into();
        s.upsert_thread(a, &ghost).unwrap();
        refresh_inbox(&s, a, &Fetcher, &|| {}).unwrap();
        let ids: Vec<String> = s.list_threads(a, 50, 0, InboxType::Default).unwrap().into_iter().map(|t| t.id).collect();
        assert!(!ids.contains(&"t-gone".to_owned()));
        assert!(ids.contains(&"t1".to_owned()));
        assert!(s.get_thread(a, "t-gone").unwrap().is_some());
    }

    #[test]
    fn refresh_inbox_does_not_overwrite_full_message_bodies_already_stored() {
        let s = store();
        let a = account(&s, "a@example.com");
        open_thread(&s, a, "t1", &Fetcher, &|| {}).unwrap();
        refresh_inbox(&s, a, &Fetcher, &|| {}).unwrap();
        assert_eq!(s.get_messages(a, "t1").unwrap()[1].body_html.as_deref(), Some("<p>Reply html</p>"));
    }

    #[test]
    fn open_thread_stores_full_bodies_and_the_thread_row() {
        let s = store();
        let a = account(&s, "a@example.com");
        let notified = Cell::new(0);
        open_thread(&s, a, "t1", &Fetcher, &|| notified.set(notified.get() + 1)).unwrap();
        assert_eq!(s.get_thread(a, "t1").unwrap().unwrap().snippet, "Latest reply");
        assert_eq!(s.get_messages(a, "t1").unwrap().len(), 2);
        assert_eq!(notified.get(), 1);
    }

    #[test]
    fn refresh_label_view_upserts_the_label_s_threads() {
        struct Labelled;
        impl GmailApi for Labelled {
            fn list_thread_stubs(
                &self,
                opts: &ThreadListOptions,
            ) -> GoogleResult<gn_google::gmail::client::ThreadStubPage> {
                assert_eq!(opts.label_ids, ["Label_1"]);
                assert_eq!(opts.max_results, Some(50));
                Ok(gn_google::gmail::client::ThreadStubPage {
                    threads: vec![GmailThreadStub { id: "t1".into(), snippet: None }],
                    next_page_token: None,
                })
            }
            fn get_thread_metadata(&self, _id: &str) -> GoogleResult<GmailApiThread> {
                Ok(thread_metadata())
            }
        }
        let s = store();
        let a = account(&s, "a@example.com");
        refresh_label_view(&s, a, "Label_1", &Labelled, &|| {}).unwrap();
        assert!(s.get_thread(a, "t1").unwrap().is_some());
    }
}
