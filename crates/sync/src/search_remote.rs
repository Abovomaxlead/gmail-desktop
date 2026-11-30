//! Server-side search: runs a raw Gmail search query against the API (rather
//! than the local store), upserts each matching thread's metadata into SQLite as
//! it's fetched, and returns the resulting local thread rows to the caller.
//! Pages through Gmail's results so a search is not silently capped at the
//! first page.

use std::collections::HashSet;

use gn_core::types::{RemoteSearchResult, ThreadRow};
use gn_google::gmail::client::ThreadListOptions;
use gn_google::gmail::mapping::map_thread;
use gn_store::Store;

use crate::{GmailApi, Notify, Result};

/// Gmail's own page size for thread lists.
const PAGE_SIZE: usize = 50;
/// How many threads we are willing to pull for one search. The cap exists
/// because every stub costs an extra metadata call; it is high enough that a
/// search reads as complete and low enough to stay responsive. When it is hit,
/// `capped` says so.
pub const DEFAULT_MAX: usize = 200;

/// Search Gmail and mirror the hits locally. Pages until Gmail runs out of
/// results or `max` threads have been fetched, whichever comes first.
pub fn remote_search_paged(
    store: &Store,
    account_id: i64,
    raw_query: &str,
    client: &dyn GmailApi,
    notify: Notify<'_>,
    max: usize,
) -> Result<RemoteSearchResult> {
    let mut out: Vec<ThreadRow> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut page_token: Option<String> = None;
    let mut capped = false;

    while out.len() < max {
        let page = client.list_thread_stubs(&ThreadListOptions {
            q: Some(raw_query.to_owned()),
            max_results: Some(PAGE_SIZE.min(max - out.len()) as u32),
            page_token: page_token.clone(),
            ..Default::default()
        })?;
        for stub in &page.threads {
            if !seen.insert(stub.id.clone()) {
                continue;
            }
            let (thread, _) = map_thread(&client.get_thread_metadata(&stub.id)?);
            store.upsert_thread(account_id, &thread)?;
            if let Some(row) = store.get_thread(account_id, &thread.id)? {
                out.push(row);
            }
        }
        if !page.threads.is_empty() {
            notify();
        }
        let Some(next) = page.next_page_token else { break };
        page_token = Some(next);
        if out.len() >= max {
            capped = true;
            break;
        }
    }
    Ok(RemoteSearchResult { threads: out, capped })
}

/// Back-compatible shape for callers that only want the rows.
pub fn remote_search(store: &Store, account_id: i64, raw_query: &str, client: &dyn GmailApi, notify: Notify<'_>) -> Result<Vec<ThreadRow>> {
    Ok(remote_search_paged(store, account_id, raw_query, client, notify, DEFAULT_MAX)?.threads)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gn_google::GoogleResult;
    use gn_google::gmail::api_types::{GmailApiThread, GmailThreadStub};
    use gn_google::gmail::client::ThreadStubPage;
    use parking_lot::Mutex;

    use super::*;
    use crate::testutil::{account, store, thread_metadata};

    /// Serves `total` synthetic threads in pages of `page_size`.
    struct Paging {
        total: usize,
        page_size: usize,
        seen_q: Mutex<String>,
    }

    impl Paging {
        fn new(total: usize, page_size: usize) -> Self {
            Self { total, page_size, seen_q: Mutex::default() }
        }
    }

    impl GmailApi for Paging {
        fn list_thread_stubs(&self, opts: &ThreadListOptions) -> GoogleResult<ThreadStubPage> {
            *self.seen_q.lock() = opts.q.clone().unwrap_or_default();
            let start: usize = opts.page_token.as_deref().map_or(0, |t| t.parse().unwrap());
            let end = (start + self.page_size.min(opts.max_results.unwrap_or(self.page_size as u32) as usize)).min(self.total);
            let threads = (start..end).map(|i| GmailThreadStub { id: format!("t{i}"), snippet: None }).collect();
            Ok(ThreadStubPage { threads, next_page_token: (end < self.total).then(|| end.to_string()) })
        }
        fn get_thread_metadata(&self, id: &str) -> GoogleResult<GmailApiThread> {
            Ok(GmailApiThread { id: id.to_owned(), ..thread_metadata() })
        }
    }

    #[test]
    fn passes_the_raw_query_through_hydrates_and_returns_rows() {
        let s = store();
        let a = account(&s, "a@x.com");
        let client = Paging::new(1, 50);
        let notified = Cell::new(0);
        let rows = remote_search(&s, a, "from:bob older_than:1y", &client, &|| notified.set(notified.get() + 1)).unwrap();
        assert_eq!(*client.seen_q.lock(), "from:bob older_than:1y");
        assert_eq!(rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["t0"]);
        assert!(s.get_thread(a, "t0").unwrap().is_some());
        assert_eq!(notified.get(), 1);
    }

    #[test]
    fn follows_next_page_token_past_the_first_page() {
        let s = store();
        let a = account(&s, "a@x.com");
        let r = remote_search_paged(&s, a, "q", &Paging::new(120, 50), &|| {}, DEFAULT_MAX).unwrap();
        assert_eq!(r.threads.len(), 120);
        assert!(!r.capped);
    }

    #[test]
    fn stops_at_the_cap_and_says_it_was_capped() {
        let s = store();
        let a = account(&s, "a@x.com");
        let r = remote_search_paged(&s, a, "q", &Paging::new(500, 50), &|| {}, 60).unwrap();
        assert_eq!(r.threads.len(), 60);
        assert!(r.capped);
    }

    #[test]
    fn never_returns_the_same_thread_twice() {
        struct Repeating(Mutex<u32>);
        impl GmailApi for Repeating {
            // Gmail can repeat a thread when threads shift between pages.
            fn list_thread_stubs(&self, _opts: &ThreadListOptions) -> GoogleResult<ThreadStubPage> {
                let mut calls = self.0.lock();
                *calls += 1;
                let stub = |id: &str| GmailThreadStub { id: id.into(), snippet: None };
                Ok(if *calls == 1 {
                    ThreadStubPage { threads: vec![stub("a"), stub("b")], next_page_token: Some("p2".into()) }
                } else {
                    ThreadStubPage { threads: vec![stub("b")], next_page_token: None }
                })
            }
            fn get_thread_metadata(&self, id: &str) -> GoogleResult<GmailApiThread> {
                Ok(GmailApiThread { id: id.to_owned(), ..thread_metadata() })
            }
        }
        let s = store();
        let a = account(&s, "a@x.com");
        let r = remote_search_paged(&s, a, "q", &Repeating(Mutex::new(0)), &|| {}, DEFAULT_MAX).unwrap();
        assert_eq!(r.threads.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    }

    #[test]
    fn returns_nothing_for_a_query_with_no_hits() {
        let s = store();
        let a = account(&s, "a@x.com");
        let r = remote_search_paged(&s, a, "nope", &Paging::new(0, 50), &|| {}, DEFAULT_MAX).unwrap();
        assert!(r.threads.is_empty());
        assert!(!r.capped);
    }
}
