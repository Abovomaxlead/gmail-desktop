//! Makes thread mutations survive being offline. Every action stays
//! server-first; when the call fails for a reason that is plainly transport (no
//! network, a 5xx, a rate limit) the change is applied locally anyway and queued
//! for replay, so archiving on a train behaves like archiving at a desk. A real
//! rejection (404, 403, a bad label id) still fails, because pretending it worked
//! would leave the local store permanently ahead of Gmail.

use gn_core::types::Queued;
use gn_google::GoogleResult;
use gn_store::{PendingKind, Store, now_ms};

use crate::{GmailApi, Notify, Result};

/// Apply a queued action to the local store. Trash deletes the rows, exactly as
/// the online path does, so the two cannot drift.
fn apply_local(store: &Store, account_id: i64, thread_id: &str, kind: PendingKind, add: &[String], remove: &[String]) -> Result<()> {
    match kind {
        PendingKind::Trash => store.delete_thread_rows(account_id, thread_id),
        PendingKind::Modify => store.set_thread_labels(account_id, thread_id, add, remove),
    }
}

fn call_server(client: &dyn GmailApi, thread_id: &str, kind: PendingKind, add: &[String], remove: &[String]) -> GoogleResult<()> {
    match kind {
        PendingKind::Trash => client.trash_thread(thread_id),
        PendingKind::Modify => client.modify_thread(thread_id, add, remove),
    }
}

/// One thread mutation: the Gmail call and its local mirror.
#[derive(Debug, Clone, Copy)]
pub struct Mutation<'a> {
    pub thread_id: &'a str,
    pub kind: PendingKind,
    pub add: &'a [String],
    pub remove: &'a [String],
}

/// Run a thread mutation, queueing it instead of failing when the machine cannot
/// reach Gmail. Returns whether the change was queued, so the caller can tell
/// the user their action is pending rather than done.
pub fn run_or_queue(store: &Store, account_id: i64, mutation: &Mutation<'_>, client: &dyn GmailApi, notify: Notify<'_>) -> Result<Queued> {
    let Mutation { thread_id, kind, add, remove } = *mutation;
    match call_server(client, thread_id, kind, add, remove) {
        Ok(()) => {
            apply_local(store, account_id, thread_id, kind, add, remove)?;
            notify();
            Ok(Queued { queued: false })
        }
        Err(e) if e.is_transient() => {
            // Keep the user's change visible and replay it later.
            apply_local(store, account_id, thread_id, kind, add, remove)?;
            store.enqueue_action(account_id, thread_id, kind, add, remove, now_ms())?;
            notify();
            Ok(Queued { queued: true })
        }
        Err(e) => Err(e.into()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReplayOutcome {
    pub sent: u32,
    pub dropped: u32,
}

/// Replay everything queued for an account, oldest first. Stops at the first
/// transient failure: the network is evidently still down, and continuing would
/// burn every row's retry budget in one pass. A permanent failure drops the row —
/// the next delta sync reconciles whatever the local store got wrong.
pub fn process_action_queue(store: &Store, account_id: i64, client: &dyn GmailApi, notify: Notify<'_>, now: i64) -> Result<ReplayOutcome> {
    let mut out = ReplayOutcome::default();
    for action in store.claim_due_actions(account_id, now)? {
        match call_server(client, &action.thread_id, action.kind, &action.add, &action.remove) {
            Ok(()) => {
                store.delete_action(action.id)?;
                out.sent += 1;
            }
            Err(e) if e.is_transient() => {
                store.fail_action(action.id, &e.to_string(), now)?;
                break;
            }
            Err(e) => {
                log::warn!("[action-queue] dropping unreplayable action {}: {e}", action.id);
                store.delete_action(action.id)?;
                out.dropped += 1;
            }
        }
    }
    if out.sent > 0 || out.dropped > 0 {
        notify();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use gn_google::error::GoogleError;
    use gn_google::gmail::GmailClient;
    use gn_google::gmail::client::StaticToken;

    use super::*;
    use crate::testutil::{ActorFake, Reply, StubServer, offline, seeded, store, account, strings, thread};

    fn m<'a>(kind: PendingKind, add: &'a [String], remove: &'a [String]) -> Mutation<'a> {
        Mutation { thread_id: "t1", kind, add, remove }
    }

    fn labels_of(s: &Store, a: i64) -> Vec<String> {
        s.get_thread(a, "t1").unwrap().unwrap().label_ids
    }

    #[test]
    fn transport_failures_are_transient_and_real_rejections_are_not() {
        assert!(offline().is_transient());
        assert!(GoogleError::http(429, "rate limited").is_transient());
        assert!(GoogleError::http(503, "server").is_transient());
        assert!(GoogleError::http(502, "Gmail API 502 Bad Gateway").is_transient());
        assert!(!GoogleError::http(404, "not found").is_transient());
        assert!(!GoogleError::http(403, "forbidden").is_transient());
        assert!(!GoogleError::http(400, "bad label").is_transient());
    }

    #[test]
    fn run_or_queue_applies_locally_and_queues_nothing_when_the_call_succeeds() {
        let (s, a) = seeded();
        let actor = ActorFake::default();
        let r = run_or_queue(&s, a, &m(PendingKind::Modify, &[], &strings(&["INBOX"])), &actor, &|| {}).unwrap();
        assert!(!r.queued);
        assert_eq!(actor.calls(), ["modify t1 + -INBOX"]);
        assert!(!labels_of(&s, a).contains(&"INBOX".to_owned()));
        assert_eq!(s.count_pending_actions(a).unwrap(), 0);
    }

    #[test]
    fn run_or_queue_keeps_the_change_and_queues_it_when_offline() {
        let (s, a) = seeded();
        let actor = ActorFake::failing(offline());
        let r = run_or_queue(&s, a, &m(PendingKind::Modify, &strings(&["STARRED"]), &[]), &actor, &|| {}).unwrap();
        assert!(r.queued);
        // The user's change stays visible...
        assert!(labels_of(&s, a).contains(&"STARRED".to_owned()));
        // ...and is remembered for replay.
        assert_eq!(s.count_pending_actions(a).unwrap(), 1);
    }

    #[test]
    fn run_or_queue_queues_a_trash_and_removes_the_rows_locally() {
        let (s, a) = seeded();
        run_or_queue(&s, a, &m(PendingKind::Trash, &[], &[]), &ActorFake::failing(offline()), &|| {}).unwrap();
        assert!(s.get_thread(a, "t1").unwrap().is_none());
        assert_eq!(s.claim_due_actions(a, i64::MAX).unwrap()[0].kind, PendingKind::Trash);
    }

    #[test]
    fn run_or_queue_rethrows_a_real_rejection_instead_of_queueing_it() {
        let (s, a) = seeded();
        let actor = ActorFake::failing(GoogleError::http(400, "no such label"));
        let err = run_or_queue(&s, a, &m(PendingKind::Modify, &strings(&["Nope"]), &[]), &actor, &|| {}).unwrap_err();
        assert!(err.to_string().contains("no such label"));
        assert_eq!(s.count_pending_actions(a).unwrap(), 0);
        // Local state untouched: the action never happened.
        assert!(!labels_of(&s, a).contains(&"Nope".to_owned()));
    }

    #[test]
    fn replays_queued_actions_in_the_order_they_were_made() {
        let (s, a) = seeded();
        s.enqueue_action(a, "t1", PendingKind::Modify, &[], &strings(&["INBOX"]), 1).unwrap();
        s.enqueue_action(a, "t1", PendingKind::Modify, &strings(&["STARRED"]), &[], 2).unwrap();
        let actor = ActorFake::default();
        let r = process_action_queue(&s, a, &actor, &|| {}, 10).unwrap();
        assert_eq!(actor.calls(), ["modify t1 + -INBOX", "modify t1 +STARRED -"]);
        assert_eq!(r, ReplayOutcome { sent: 2, dropped: 0 });
        assert_eq!(s.count_pending_actions(a).unwrap(), 0);
    }

    #[test]
    fn leaves_the_queue_alone_while_still_offline_and_backs_off() {
        let (s, a) = seeded();
        s.enqueue_action(a, "t1", PendingKind::Modify, &[], &strings(&["INBOX"]), 1).unwrap();
        let r = process_action_queue(&s, a, &ActorFake::failing(offline()), &|| {}, 10).unwrap();
        assert_eq!(r, ReplayOutcome::default());
        assert_eq!(s.count_pending_actions(a).unwrap(), 1);
        // Backed off, so it is no longer due at the same instant.
        assert!(s.claim_due_actions(a, 10).unwrap().is_empty());
    }

    #[test]
    fn stops_at_the_first_transient_failure_rather_than_burning_every_retry() {
        let (s, a) = seeded();
        s.enqueue_action(a, "t1", PendingKind::Modify, &[], &strings(&["INBOX"]), 1).unwrap();
        s.enqueue_action(a, "t1", PendingKind::Modify, &strings(&["STARRED"]), &[], 2).unwrap();
        let actor = ActorFake::failing(offline());
        process_action_queue(&s, a, &actor, &|| {}, 10).unwrap();
        assert_eq!(actor.calls().len(), 1);
        assert_eq!(s.claim_due_actions(a, 10_000_000).unwrap().len(), 2);
    }

    #[test]
    fn drops_an_action_gmail_permanently_rejects() {
        let (s, a) = seeded();
        s.enqueue_action(a, "t1", PendingKind::Modify, &strings(&["Gone"]), &[], 1).unwrap();
        let actor = ActorFake::failing(GoogleError::http(404, "not found"));
        let r = process_action_queue(&s, a, &actor, &|| {}, 10).unwrap();
        assert_eq!(r, ReplayOutcome { sent: 0, dropped: 1 });
        assert_eq!(s.count_pending_actions(a).unwrap(), 0);
    }

    #[test]
    fn does_nothing_and_notifies_nobody_on_an_empty_queue() {
        let (s, a) = seeded();
        let notified = std::cell::Cell::new(0);
        let actor = ActorFake::default();
        let r = process_action_queue(&s, a, &actor, &|| notified.set(notified.get() + 1), 10).unwrap();
        assert!(actor.calls().is_empty());
        assert_eq!(notified.get(), 0);
        assert_eq!(r, ReplayOutcome::default());
    }

    #[test]
    fn keeps_accounts_separate() {
        let (s, a) = seeded();
        let other = account(&s, "b@x.com");
        s.enqueue_action(other, "t9", PendingKind::Modify, &[], &strings(&["INBOX"]), 1).unwrap();
        let actor = ActorFake::default();
        process_action_queue(&s, a, &actor, &|| {}, 10).unwrap();
        assert!(actor.calls().is_empty());
        assert_eq!(s.count_pending_actions(other).unwrap(), 1);
    }

    #[test]
    fn a_failed_replay_records_the_error_and_the_next_attempt_time() {
        let (s, a) = seeded();
        let id = s.enqueue_action(a, "t1", PendingKind::Modify, &[], &strings(&["INBOX"]), 1).unwrap();
        s.fail_action(id, "offline", 1_000).unwrap();
        let action = &s.claim_due_actions(a, 10_000_000).unwrap()[0];
        assert_eq!(action.attempts, 1);
        assert_eq!(action.last_error.as_deref(), Some("offline"));
        assert_eq!(action.next_attempt_at, 1_000 + 2_000);
    }

    // The same flows through the real HTTP client, so the GmailApi wiring and the
    // client's error classification are covered end to end.
    fn client(server: &StubServer) -> GmailClient {
        GmailClient::new(std::sync::Arc::new(StaticToken("tok".into())))
            .with_base_url(server.url.clone())
            .with_sleep(|_| {})
    }

    #[test]
    fn real_client_a_503_queues_and_a_400_is_rejected() {
        let busy = StubServer::start(|_, _| Reply::json(503, serde_json::json!({"error": "busy"})));
        let (s, a) = seeded();
        let r = run_or_queue(&s, a, &m(PendingKind::Modify, &[], &strings(&["INBOX"])), &client(&busy), &|| {}).unwrap();
        assert!(r.queued);
        assert_eq!(s.count_pending_actions(a).unwrap(), 1);

        let bad = StubServer::start(|_, _| Reply::json(400, serde_json::json!({"error": "bad label"})));
        let (s, a) = seeded();
        assert!(run_or_queue(&s, a, &m(PendingKind::Modify, &strings(&["Nope"]), &[]), &client(&bad), &|| {}).is_err());
        assert_eq!(s.count_pending_actions(a).unwrap(), 0);
    }

    #[test]
    fn real_client_archive_posts_the_label_delta() {
        let ok = StubServer::start(|_, _| Reply::json(200, serde_json::json!({})));
        let s = store();
        let a = account(&s, "a@x.com");
        s.upsert_thread(a, &thread("t1", 1, false, &["INBOX"])).unwrap();
        crate::actions::archive_thread(&s, a, "t1", &client(&ok), &|| {}).unwrap();
        let req = &ok.requests()[0];
        assert_eq!(req.method, "POST");
        assert_eq!(req.path(), "/threads/t1/modify");
        assert_eq!(req.json()["removeLabelIds"], serde_json::json!(["INBOX"]));
    }
}
