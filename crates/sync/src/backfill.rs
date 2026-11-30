//! Historical mail backfill for a newly connected account. Pages through the
//! last 90 days of non-spam/trash threads (25 at a time), fetching and storing
//! any thread not already present locally, persisting a resumable page-token
//! cursor between calls, and marking the account's backfill done once the last
//! page is consumed.

use gn_google::gmail::client::ThreadListOptions;
use gn_google::gmail::mapping::map_thread;
use gn_store::Store;

use crate::{GmailApi, Notify, Result};

pub const BACKFILL_QUERY: &str = "newer_than:90d -in:spam -in:trash";
pub const BACKFILL_PAGE_SIZE: u32 = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackfillProgress {
    Done,
    More,
}

pub fn backfill_step(store: &Store, account_id: i64, client: &dyn GmailApi, notify: Notify<'_>) -> Result<BackfillProgress> {
    let state = store.get_sync_state(account_id)?;
    if state.backfill_done {
        return Ok(BackfillProgress::Done);
    }

    let page = client.list_thread_stubs(&ThreadListOptions {
        q: Some(BACKFILL_QUERY.to_owned()),
        max_results: Some(BACKFILL_PAGE_SIZE),
        page_token: state.backfill_cursor,
        ..Default::default()
    })?;

    for stub in &page.threads {
        let stored: i64 = store.with_conn(|c| {
            c.query_row(
                "SELECT COUNT(*) FROM messages WHERE account_id = ? AND thread_id = ?",
                (account_id, &stub.id),
                |r| r.get(0),
            )
        })?;
        if stored > 0 {
            continue;
        }
        let (thread, messages) = map_thread(&client.get_thread_full(&stub.id)?);
        store.upsert_thread(account_id, &thread)?;
        store.upsert_messages(account_id, &messages)?;
    }
    notify();

    if let Some(token) = page.next_page_token {
        store.set_backfill_cursor(account_id, Some(&token))?;
        return Ok(BackfillProgress::More);
    }
    store.mark_backfill_done(account_id)?;
    Ok(BackfillProgress::Done)
}

#[cfg(test)]
mod tests {
    use gn_google::GoogleResult;
    use gn_google::gmail::api_types::{GmailApiThread, GmailThreadStub};
    use gn_google::gmail::client::ThreadStubPage;
    use parking_lot::Mutex;

    use super::*;
    use crate::testutil::{account, store, thread_full};

    #[derive(Default)]
    struct TwoPages {
        log: Mutex<Vec<String>>,
    }

    impl GmailApi for TwoPages {
        fn list_thread_stubs(&self, opts: &ThreadListOptions) -> GoogleResult<ThreadStubPage> {
            self.log.lock().push(format!("list:{}", opts.page_token.as_deref().unwrap_or("first")));
            assert_eq!(opts.q.as_deref(), Some(BACKFILL_QUERY));
            assert_eq!(opts.max_results, Some(BACKFILL_PAGE_SIZE));
            Ok(match opts.page_token {
                // page 2: no next_page_token -> done
                Some(_) => ThreadStubPage { threads: vec![GmailThreadStub { id: "t1".into(), snippet: None }], next_page_token: None },
                None => ThreadStubPage {
                    threads: vec![GmailThreadStub { id: "seen-before".into(), snippet: None }],
                    next_page_token: Some("P2".into()),
                },
            })
        }
        fn get_thread_full(&self, id: &str) -> GoogleResult<GmailApiThread> {
            self.log.lock().push(format!("get:{id}"));
            Ok(thread_full())
        }
    }

    #[test]
    fn processes_one_page_saves_the_cursor_resumes_then_finishes() {
        let s = store();
        let a = account(&s, "a@example.com");
        let client = TwoPages::default();

        assert_eq!(backfill_step(&s, a, &client, &|| {}).unwrap(), BackfillProgress::More);
        assert_eq!(s.get_sync_state(a).unwrap().backfill_cursor.as_deref(), Some("P2"));

        assert_eq!(backfill_step(&s, a, &client, &|| {}).unwrap(), BackfillProgress::Done);
        assert!(s.get_sync_state(a).unwrap().backfill_done);
        assert!(s.get_thread(a, "t1").unwrap().is_some());
        assert!(!s.get_messages(a, "t1").unwrap().is_empty());
        assert!(client.log.lock().contains(&"list:P2".to_owned()));

        // done state short-circuits — no further API calls
        let before = client.log.lock().len();
        assert_eq!(backfill_step(&s, a, &client, &|| {}).unwrap(), BackfillProgress::Done);
        assert_eq!(client.log.lock().len(), before);
    }

    #[test]
    fn skips_threads_whose_messages_are_already_stored() {
        let s = store();
        let a = account(&s, "a@example.com");
        let client = TwoPages::default();
        s.set_backfill_cursor(a, Some("P2")).unwrap();
        backfill_step(&s, a, &client, &|| {}).unwrap(); // stores thread_full
        s.with_conn(|c| {
            c.execute("UPDATE sync_state SET backfill_done = 0, backfill_cursor = 'P2' WHERE account_id = ?", [a])
        })
        .unwrap();
        let gets = |c: &TwoPages| c.log.lock().iter().filter(|l| l.starts_with("get:")).count();
        let before = gets(&client);
        backfill_step(&s, a, &client, &|| {}).unwrap();
        assert_eq!(gets(&client), before); // no refetch
    }
}
