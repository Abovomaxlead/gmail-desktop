//! Backend-level tests: the `ipc.ts` handlers' semantics (server-first mutations,
//! offline queueing, broadcasts, caches, reconnect, notifications) against a
//! recording Gmail stub, fake auth/OS/toast collaborators and a real SQLite store.

use gn_core::settings::{NotifClick, Settings};
use gn_core::types::{ComposePayload, ConnectionState, StoreScope};
use gn_store::transfers::EnqueueTransfer;
use serde_json::json;

use super::*;
use crate::testutil::{Env, Reply, Recorded, env, env_with, quiet, wait_until};

/// A closed port: every Gmail call fails at the transport level, like being offline.
const OFFLINE: &str = "http://127.0.0.1:1";

fn store(env: &Env) -> &Arc<Store> {
    &env.backend.shared.store
}

fn add_account(env: &Env, email: &str) -> i64 {
    store(env).upsert_account(email, b"rt").unwrap().id
}

fn seed_thread(env: &Env, account: i64, id: &str, labels: &[&str]) {
    let t = ThreadRow {
        id: id.into(),
        snippet: "s".into(),
        subject: "Subject".into(),
        participants: "p".into(),
        last_message_at: 10,
        unread: labels.contains(&"UNREAD"),
        label_ids: labels.iter().map(|l| (*l).to_owned()).collect(),
    };
    store(env).upsert_thread(account, &t).unwrap();
}

fn thread_labels(env: &Env, account: i64, id: &str) -> Vec<String> {
    store(env).get_thread(account, id).unwrap().unwrap().label_ids
}

fn payload(from: &str) -> ComposePayload {
    ComposePayload {
        from: from.into(),
        to: vec!["bob@y.com".into()],
        subject: "Hi".into(),
        text: "hello".into(),
        html: "<p>hello</p>".into(),
        ..Default::default()
    }
}

// --- open / settings -----------------------------------------------------------

#[test]
fn a_fresh_backend_lists_no_accounts_and_default_settings() {
    let env = env(quiet);
    assert!(env.backend.list_accounts().unwrap().is_empty());
    assert_eq!(env.backend.get_settings().unwrap(), Settings::default());
    assert!(env.backend.unread_counts().unwrap().is_empty());
    assert!(env.backend.list_transfers().unwrap().is_empty());
    assert!(env.backend.list_templates().unwrap().is_empty());
    assert!(env.backend.oauth_config_error().is_some(), "no oauth.client.json was searched in");
}

#[test]
fn set_settings_persists_broadcasts_and_applies_autostart_only_when_it_changed() {
    let env = env(quiet);
    let mut s = env.backend.get_settings().unwrap();
    s.dnd = true;
    let stored = env.backend.set_settings(s.clone()).unwrap();
    assert!(stored.dnd);
    assert!(env.backend.get_settings().unwrap().dnd);
    assert_eq!(env.scopes(), [(StoreScope::Settings, None)]);
    assert!(env.os.auto_start_calls.lock().is_empty(), "autostart untouched when unchanged");

    s.auto_start = true;
    env.backend.set_settings(s.clone()).unwrap();
    s.auto_start = false;
    env.backend.set_settings(s).unwrap();
    assert_eq!(*env.os.auto_start_calls.lock(), [true, false]);
}

#[test]
fn start_reconciles_autostart_with_the_stored_setting_once() {
    let env = env(quiet);
    let s = Settings { auto_start: true, ..Settings::default() };
    store(&env).set_settings(&s).unwrap();
    env.backend.start();
    env.backend.start(); // idempotent
    assert_eq!(*env.os.auto_start_calls.lock(), [true]);
}

#[test]
fn the_default_mail_app_calls_go_to_the_os_integration() {
    let env = env(quiet);
    assert!(!env.backend.is_default_mail_app().unwrap());
    assert!(env.backend.set_default_mail_app().unwrap());
    assert!(env.backend.is_default_mail_app().unwrap());
}

#[test]
fn account_preferences_persist_and_broadcast_an_accounts_change() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    env.drain();
    env.backend.set_muted(a, true).unwrap();
    env.backend.set_account_color(a, Some("#fb4c2f".into())).unwrap();
    env.backend.set_account_badge_enabled(a, false).unwrap();
    env.backend.set_notify_sound(a, NotifySoundId::Pop).unwrap();
    let row = &env.backend.list_accounts().unwrap()[0];
    assert!(row.notifications_muted && !row.badge_enabled);
    assert_eq!(row.color.as_deref(), Some("#fb4c2f"));
    assert_eq!(row.notify_sound, NotifySoundId::Pop);
    assert_eq!(env.scopes(), [(StoreScope::Accounts, None); 4]);
}

#[test]
fn templates_round_trip() {
    let env = env(quiet);
    let t = env.backend.create_template("Greeting", "<p>Hi</p>").unwrap();
    env.backend.rename_template(t.id, "Hello").unwrap();
    assert_eq!(env.backend.list_templates().unwrap()[0].name, "Hello");
    env.backend.delete_template(t.id).unwrap();
    assert!(env.backend.list_templates().unwrap().is_empty());
}

// --- accounts ------------------------------------------------------------------

#[test]
fn add_account_stores_the_encrypted_token_evicts_caches_and_broadcasts() {
    let env = env(quiet);
    env.auth.will_sign_in("new@x.com", "rt-1");
    let row = env.backend.add_account().unwrap();
    assert_eq!(row.email, "new@x.com");
    assert_eq!(store(&env).get_refresh_token_enc(row.id).unwrap().unwrap(), b"rt-1"); // PlaintextCipher in tests
    assert_eq!(env.auth.hints.lock().as_slice(), [None]);
    assert_eq!(env.scopes(), [(StoreScope::Accounts, None)]);

    // Same account again re-uses the row (upsert by email).
    env.auth.will_sign_in("new@x.com", "rt-2");
    assert_eq!(env.backend.add_account().unwrap().id, row.id);
    assert_eq!(env.backend.list_accounts().unwrap().len(), 1);
}

#[test]
fn add_account_failure_surfaces_and_stores_nothing() {
    let env = env(quiet);
    env.auth.will_fail("consent cancelled");
    assert!(env.backend.add_account().unwrap_err().to_string().contains("consent cancelled"));
    assert!(env.backend.list_accounts().unwrap().is_empty());
}

#[test]
fn reconnecting_an_unknown_account_is_reported() {
    let env = env(quiet);
    assert_eq!(env.backend.reconnect_account(99).unwrap(), ReconnectResult::UnknownAccount);
}

#[test]
fn a_matching_reconnect_replaces_the_token_and_mints_a_fresh_access_token() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    store(&env).set_connection_state(a, ConnectionState::ReconnectNeeded).unwrap();
    // Warm the provider so the eviction is observable: its cached token is `tok-1`.
    assert_eq!(env.backend.shared.clients.access_token(a).unwrap(), "tok-1");
    env.drain();

    env.auth.will_sign_in("A@X.com", "rt-new"); // case differs: still the same account
    assert_eq!(env.backend.reconnect_account(a).unwrap(), ReconnectResult::Ok { email: "A@X.com".into() });
    assert_eq!(env.auth.hints.lock().as_slice(), [Some("a@x.com".to_owned())], "the account's own address is the login hint");
    assert_eq!(env.backend.list_accounts().unwrap().len(), 1, "the stored row was updated, not duplicated");
    assert_eq!(store(&env).get_refresh_token_enc(a).unwrap().unwrap(), b"rt-new");
    assert_eq!(store(&env).get_account(a).unwrap().unwrap().connection_state, ConnectionState::Connected);
    assert_eq!(env.scopes(), [(StoreScope::Accounts, None)]);
    // The cached provider (still holding the pre-reconnect token) was evicted.
    assert_eq!(env.backend.shared.clients.access_token(a).unwrap(), "tok-2");
}

#[test]
fn reconnecting_as_somebody_else_persists_nothing() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    store(&env).set_connection_state(a, ConnectionState::ReconnectNeeded).unwrap();
    env.drain();
    env.auth.will_sign_in("other@x.com", "rt-other");
    assert_eq!(
        env.backend.reconnect_account(a).unwrap(),
        ReconnectResult::WrongAccount { expected: "a@x.com".into(), actual: "other@x.com".into() }
    );
    assert_eq!(store(&env).get_refresh_token_enc(a).unwrap().unwrap(), b"rt");
    assert_eq!(store(&env).get_account(a).unwrap().unwrap().connection_state, ConnectionState::ReconnectNeeded);
    assert_eq!(env.backend.list_accounts().unwrap().len(), 1, "no second account was added");
    assert!(env.scopes().is_empty(), "nothing changed, nothing broadcast");
}

#[test]
fn a_failed_reconnect_flow_reports_failure_and_touches_nothing() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    env.auth.will_fail("tab closed");
    match env.backend.reconnect_account(a).unwrap() {
        ReconnectResult::Failed { message } => assert!(message.contains("tab closed")),
        other => panic!("expected Failed, got {other:?}"),
    }
    assert_eq!(store(&env).get_refresh_token_enc(a).unwrap().unwrap(), b"rt");
}

#[test]
fn removing_an_account_drops_its_caches_queue_and_rows() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    store(&env).enqueue_action(a, "t1", PendingKind::Modify, &[], &["INBOX".to_owned()], 1).unwrap();
    store(&env).set_send_as_cache(a, &[SendAsAlias {
        email: "alias@x.com".into(),
        display_name: String::new(),
        is_primary: false,
        is_default: false,
        verified: true,
        signature: String::new(),
    }]).unwrap();
    env.backend.shared.caches.avatar_put(a, "u", None);
    env.drain();

    env.backend.remove_account(a).unwrap();
    assert!(env.backend.list_accounts().unwrap().is_empty());
    assert_eq!(store(&env).count_pending_actions(a).unwrap(), 0);
    assert!(env.backend.get_send_as_cache(a).unwrap().is_empty());
    assert!(env.backend.shared.caches.avatar_get(a, "u").is_none());
    assert_eq!(env.scopes(), [(StoreScope::Accounts, None)]);
}

// --- thread mutations: server-first, offline queue -------------------------------

#[test]
fn archive_goes_to_gmail_first_then_updates_the_store_and_broadcasts() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    seed_thread(&env, a, "t1", &["INBOX", "UNREAD"]);
    env.drain();
    assert_eq!(env.backend.archive_thread(a, "t1").unwrap(), Queued { queued: false });
    let req = &env.server.requests()[0];
    assert_eq!((req.method.as_str(), req.path()), ("POST", "/threads/t1/modify"));
    assert_eq!(req.json()["removeLabelIds"], json!(["INBOX"]));
    assert!(!thread_labels(&env, a, "t1").contains(&"INBOX".to_owned()));
    assert_eq!(env.scopes(), [(StoreScope::Threads, Some(a))]);
}

#[test]
fn an_offline_mutation_is_applied_locally_queued_and_reported_as_pending() {
    let env = env_with(quiet, Some(OFFLINE));
    let a = add_account(&env, "a@x.com");
    seed_thread(&env, a, "t1", &["INBOX"]);
    assert_eq!(env.backend.set_thread_starred(a, "t1", true).unwrap(), Queued { queued: true });
    assert!(thread_labels(&env, a, "t1").contains(&"STARRED".to_owned()), "the user's change stays visible");
    assert_eq!(env.backend.sync_status(a).unwrap(), SyncStatus { backfill_done: false, pending_actions: 1 });
    // Trash offline: rows vanish locally, the trash is queued.
    assert!(env.backend.trash_thread(a, "t1").unwrap().queued);
    assert!(store(&env).get_thread(a, "t1").unwrap().is_none());
    assert_eq!(env.backend.sync_status(a).unwrap().pending_actions, 2);
}

#[test]
fn a_real_gmail_rejection_is_an_error_and_leaves_the_store_alone() {
    let env = env(|_| Reply::status(400));
    let a = add_account(&env, "a@x.com");
    seed_thread(&env, a, "t1", &["INBOX"]);
    assert!(env.backend.set_thread_labels(a, "t1", &["Nope".to_owned()], &[]).is_err());
    assert_eq!(thread_labels(&env, a, "t1"), ["INBOX"]);
    assert_eq!(env.backend.sync_status(a).unwrap().pending_actions, 0);
}

#[test]
fn each_mutation_sends_the_right_label_delta() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    seed_thread(&env, a, "t1", &["INBOX", "UNREAD"]);
    let b = &env.backend;
    b.set_thread_read(a, "t1", true).unwrap();
    b.set_thread_read(a, "t1", false).unwrap();
    b.set_thread_starred(a, "t1", false).unwrap();
    b.report_spam(a, "t1").unwrap();
    b.mute_thread(a, "t1").unwrap();
    b.set_thread_important(a, "t1", true).unwrap();
    b.move_thread(a, "t1", "Label_1", Some("INBOX")).unwrap();
    b.move_thread(a, "t1", "Label_1", Some("Label_1")).unwrap(); // never removes the target itself
    let deltas: Vec<(Vec<String>, Vec<String>)> = env
        .server
        .requests()
        .iter()
        .map(|r| {
            let j = r.json();
            let list = |k: &str| j[k].as_array().map_or(vec![], |v| v.iter().map(|x| x.as_str().unwrap().to_owned()).collect());
            (list("addLabelIds"), list("removeLabelIds"))
        })
        .collect();
    let v = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        deltas,
        [
            (v(&[]), v(&["UNREAD"])),
            (v(&["UNREAD"]), v(&[])),
            (v(&[]), v(&["STARRED"])),
            (v(&["SPAM"]), v(&["INBOX"])),
            (v(&["MUTE"]), v(&["INBOX"])),
            (v(&["IMPORTANT"]), v(&[])),
            (v(&["Label_1"]), v(&["INBOX"])),
            (v(&["Label_1"]), v(&[])),
        ]
    );
}

#[test]
fn moving_to_trash_uses_the_trash_endpoint_and_untrash_rereads_the_thread() {
    let env = env(|r| {
        if r.path() == "/threads/t1" {
            return Reply::ok(json!({"id": "t1", "messages": [{"id": "m1", "threadId": "t1", "labelIds": ["INBOX"],
                "payload": {"mimeType": "text/plain", "headers": [{"name": "Subject", "value": "Back"}]}}]}));
        }
        Reply::ok(json!({}))
    });
    let a = add_account(&env, "a@x.com");
    seed_thread(&env, a, "t1", &["INBOX"]);
    env.backend.move_thread(a, "t1", "TRASH", Some("INBOX")).unwrap();
    assert_eq!(env.server.requests()[0].path(), "/threads/t1/trash");
    assert!(store(&env).get_thread(a, "t1").unwrap().is_none());
    env.backend.untrash_thread(a, "t1").unwrap();
    let paths: Vec<String> = env.server.requests().iter().map(|r| r.path().to_owned()).collect();
    assert_eq!(paths, ["/threads/t1/trash", "/threads/t1/untrash", "/threads/t1"]);
    assert_eq!(store(&env).get_thread(a, "t1").unwrap().unwrap().subject, "Back");
}

#[test]
fn bulk_modify_reports_per_thread_failures_and_broadcasts_once() {
    let env = env(|r| if r.path() == "/threads/t2/modify" { Reply::status(404) } else { Reply::ok(json!({})) });
    let a = add_account(&env, "a@x.com");
    for t in ["t1", "t2", "t3"] {
        seed_thread(&env, a, t, &["INBOX"]);
    }
    env.drain();
    let ids: Vec<String> = ["t1", "t2", "t3"].iter().map(|s| (*s).to_owned()).collect();
    let r = env.backend.bulk_modify(a, &ids, BulkAction::Archive).unwrap();
    assert_eq!(r.ok, ["t1", "t3"]);
    assert_eq!(r.failed.len(), 1);
    assert_eq!(r.failed[0].thread_id, "t2");
    assert_eq!(env.scopes(), [(StoreScope::Threads, Some(a))]);
}

#[test]
fn snooze_and_unsnooze_broadcast_threads_and_snoozes() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    seed_thread(&env, a, "t1", &["INBOX"]);
    env.drain();
    env.backend.snooze_thread(a, "t1", 5_000).unwrap();
    assert_eq!(env.scopes(), [(StoreScope::Threads, Some(a)), (StoreScope::Snoozes, Some(a))]);
    assert_eq!(env.backend.list_snoozed(a).unwrap().len(), 1);
    env.backend.unsnooze_thread(a, "t1").unwrap();
    assert!(env.backend.list_snoozed(a).unwrap().is_empty());
    assert!(thread_labels(&env, a, "t1").contains(&"INBOX".to_owned()));
}

#[test]
fn listing_pages_report_the_label_total_and_default_page_size() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    for i in 0..3 {
        seed_thread(&env, a, &format!("t{i}"), &["INBOX"]);
    }
    seed_thread(&env, a, "starred", &["STARRED"]);
    let page = env.backend.list_threads(a, 0, None, InboxType::Default).unwrap();
    assert_eq!((page.threads.len(), page.total), (3, 3));
    let page = env.backend.list_threads(a, 2, Some(2), InboxType::Default).unwrap();
    assert_eq!((page.threads.len(), page.total), (1, 3));
    let by_label = env.backend.list_threads_by_label(a, "STARRED", 0, None).unwrap();
    assert_eq!((by_label.threads.len(), by_label.total), (1, 1));
    assert_eq!(env.backend.unread_counts().unwrap().get(&a), Some(&0));
    assert_eq!(env.backend.view_counts(a).unwrap().starred, 1);
}

#[test]
fn search_local_resolves_from_me_against_the_account_address() {
    let env = env(quiet);
    let a = add_account(&env, "me@x.com");
    let mut m = gn_core::types::MessageRow {
        id: "m1".into(),
        thread_id: "t1".into(),
        from: "Me <me@x.com>".into(),
        to: "bob@y.com".into(),
        cc: String::new(),
        subject: "Mine".into(),
        date: 5,
        header_date: None,
        message_id_header: String::new(),
        references_header: String::new(),
        body_html: None,
        body_text: Some("body".into()),
        attachments: vec![],
        label_ids: vec!["INBOX".into()],
    };
    seed_thread(&env, a, "t1", &["INBOX"]);
    store(&env).upsert_messages(a, &[m.clone()]).unwrap();
    m.id = "m2".into();
    assert_eq!(env.backend.search_local(a, "from:me", None).unwrap().len(), 1);
    assert!(env.backend.search_local(a, "from:nobody", None).unwrap().is_empty());
}

#[test]
fn open_thread_fetches_full_bodies_and_returns_thread_and_messages() {
    let env = env(|r| {
        if r.path() == "/threads/t9" {
            return Reply::ok(json!({"id": "t9", "messages": [{
                "id": "m1", "threadId": "t9", "labelIds": ["INBOX"], "snippet": "snip", "internalDate": "1720000000000",
                "payload": {"mimeType": "text/plain", "headers": [{"name": "Subject", "value": "Opened"}],
                            "body": {"data": "aGVsbG8"}}}]}));
        }
        Reply::ok(json!({}))
    });
    let a = add_account(&env, "a@x.com");
    let opened = env.backend.open_thread(a, "t9").unwrap();
    assert_eq!(opened.thread.subject, "Opened");
    assert_eq!(opened.messages.len(), 1);
    assert_eq!(opened.messages[0].body_text.as_deref(), Some("hello"));
}

// --- compose / outbox / drafts -----------------------------------------------------

#[test]
fn send_refuses_a_from_address_the_account_may_not_use() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    let err = env.backend.send(a, payload("stranger@elsewhere.com")).unwrap_err().to_string();
    assert!(err.contains("Cannot send from stranger@elsewhere.com"), "{err}");
    assert!(env.backend.list_outbox(a).unwrap().is_empty());
}

#[test]
fn send_queues_inside_the_undo_window_and_cancel_returns_the_payload() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    env.drain();
    env.backend.send(a, payload("a@x.com")).unwrap();
    let queued = env.backend.list_outbox(a).unwrap();
    assert_eq!(queued.len(), 1);
    // The default undo window is 10 s: the message is held until then.
    assert!(queued[0].next_attempt_at >= gn_store::now_ms() + 9_000);
    assert_eq!(env.scopes(), [(StoreScope::Outbox, Some(a))]);

    let back = env.backend.cancel_outbox(a, queued[0].id).unwrap().expect("still cancellable");
    assert_eq!(back.subject, "Hi");
    assert!(env.backend.list_outbox(a).unwrap().is_empty());
    assert!(env.backend.cancel_outbox(a, queued[0].id).unwrap().is_none(), "already gone");
}

#[test]
fn a_verified_alias_may_send_and_the_message_leaves_after_the_undo_window() {
    let env = env(|r| {
        if r.path() == "/messages/send" { Reply::ok(json!({"id": "sent-1"})) } else { Reply::ok(json!({})) }
    });
    let a = add_account(&env, "a@x.com");
    store(&env)
        .set_send_as_cache(a, &[SendAsAlias {
            email: "alias@x.com".into(),
            display_name: "Alias".into(),
            is_primary: false,
            is_default: false,
            verified: true,
            signature: String::new(),
        }])
        .unwrap();
    // 5 s is the shortest undo window the settings allow.
    let s = Settings { undo_send_seconds: gn_core::settings::UndoSendSeconds::S5, ..Settings::default() };
    store(&env).set_settings(&s).unwrap();
    env.backend.start();
    env.backend.send(a, payload("alias@x.com")).unwrap();

    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(env.server.count_path("/messages/send"), 0, "held during the undo window");
    wait_until(|| env.server.count_path("/messages/send") == 1);
    wait_until(|| env.backend.list_outbox(a).unwrap().is_empty());
    let raw = env.server.requests().into_iter().find(|r| r.path() == "/messages/send").unwrap().json();
    assert!(raw["raw"].as_str().is_some_and(|r| !r.is_empty()));
}

#[test]
fn failed_sends_can_be_retried_and_discarded() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    env.backend.send(a, payload("a@x.com")).unwrap();
    let id = env.backend.list_outbox(a).unwrap()[0].id;
    store(&env).with_conn(|c| c.execute("UPDATE outbox SET state = 'failed' WHERE id = ?", [id])).unwrap();
    env.backend.retry_outbox(a, id).unwrap();
    assert_eq!(env.backend.list_outbox(a).unwrap()[0].state, OutboxState::Pending);
    store(&env).with_conn(|c| c.execute("UPDATE outbox SET state = 'failed' WHERE id = ?", [id])).unwrap();
    env.backend.discard_outbox(a, id).unwrap();
    assert!(env.backend.list_outbox(a).unwrap().is_empty());
}

#[test]
fn drafts_are_saved_listed_refreshed_and_discarded_with_drafts_broadcasts() {
    let env = env(|r| match (r.method.as_str(), r.path()) {
        ("POST", "/drafts") => Reply::ok(json!({"id": "d1"})),
        ("PUT", "/drafts/d1") => Reply::ok(json!({"id": "d1"})),
        ("GET", "/drafts") => Reply::ok(json!({"drafts": []})),
        _ => Reply::ok(json!({})),
    });
    let a = add_account(&env, "a@x.com");
    env.drain();
    let id = env.backend.save_draft(a, None, payload("a@x.com")).unwrap();
    assert_eq!(id, "d1");
    assert_eq!(env.backend.list_drafts(a).unwrap().len(), 1);
    assert_eq!(env.scopes(), [(StoreScope::Drafts, Some(a))]);
    env.backend.discard_draft(a, "d1").unwrap();
    assert!(env.backend.list_drafts(a).unwrap().is_empty());
    env.backend.refresh_drafts(a).unwrap();
}

// --- labels ---------------------------------------------------------------------------

fn labels_stub(r: &Recorded) -> Reply {
    match (r.method.as_str(), r.path()) {
        ("GET", "/labels") => Reply::ok(json!({"labels": [
            {"id": "Label_1", "name": "Work", "type": "user", "color": {"backgroundColor": "#4a86e8", "textColor": "#ffffff"}}
        ]})),
        ("POST", "/labels") | ("PATCH", "/labels/Label_1") => Reply::ok(json!({"id": "Label_1", "name": "Work", "type": "user"})),
        _ => Reply::ok(json!({})),
    }
}

#[test]
fn create_label_posts_the_color_then_resyncs_labels() {
    let env = env(labels_stub);
    let a = add_account(&env, "a@x.com");
    env.drain();
    env.backend.create_label(a, "Work", Some("#4a86e8"), None).unwrap();
    let create = env.server.requests().into_iter().find(|r| r.method == "POST").unwrap().json();
    assert_eq!(create["name"], "Work");
    assert_eq!(create["color"], json!({"backgroundColor": "#4a86e8", "textColor": "#ffffff"})); // text defaults to white
    assert_eq!(env.backend.list_labels(a).unwrap()[0].id, "Label_1");
    assert_eq!(env.scopes(), [(StoreScope::Labels, Some(a))]);
}

#[test]
fn label_visibility_updates_gmail_then_the_local_row_without_a_resync() {
    let env = env(labels_stub);
    let a = add_account(&env, "a@x.com");
    env.backend.create_label(a, "Work", None, None).unwrap();
    env.drain();
    env.backend.update_label_visibility(a, "Label_1", LabelListVisibility::Hide, MessageListVisibility::Hide).unwrap();
    let patch = env.server.requests().into_iter().rfind(|r| r.method == "PATCH").unwrap();
    assert_eq!(patch.path(), "/labels/Label_1");
    assert_eq!(patch.json(), json!({"name": "Work", "labelListVisibility": "labelHide", "messageListVisibility": "hide"}));
    assert_eq!(env.backend.list_labels(a).unwrap()[0].label_list_visibility, LabelListVisibility::Hide);
    assert_eq!(env.scopes(), [(StoreScope::Labels, Some(a))]);
}

#[test]
fn deleting_a_label_forgets_its_copy_history_and_broadcasts_threads_and_transfers() {
    let env = env(labels_stub);
    let a = add_account(&env, "a@x.com");
    let b = add_account(&env, "b@x.com");
    store(&env)
        .enqueue_transfers(&[EnqueueTransfer {
            source_account_id: b,
            target_account_id: a,
            message_id: "m1".into(),
            thread_subject: "Work".into(),
            target_label_id: "Label_1".into(),
            unread: false,
            kind: TransferKind::Copy,
            target_message_id: None,
        }])
        .unwrap();
    env.drain();
    env.backend.delete_label(a, "Label_1").unwrap();
    assert!(env.backend.list_transfers().unwrap().is_empty());
    let scopes = env.scopes();
    assert!(scopes.contains(&(StoreScope::Labels, Some(a))));
    assert!(scopes.contains(&(StoreScope::Threads, Some(a))));
    assert!(scopes.contains(&(StoreScope::Transfers, None)));
}

// --- cross-account transfers ----------------------------------------------------------------

fn transfer_stub(r: &Recorded) -> Reply {
    match (r.method.as_str(), r.path()) {
        ("GET", "/messages/m1") => Reply::ok(json!({"raw": "UkFX"})),
        ("POST", "/messages") => Reply::ok(json!({"id": "tgt-1"})),
        ("GET", "/messages") => Reply::ok(json!({"messages": [{"id": "m1", "threadId": "t1"}, {"id": "m2", "threadId": "t2"}]})),
        ("GET", "/labels") => Reply::ok(json!({"labels": [{"id": "Label_T", "name": "Werk", "type": "user"}]})),
        ("POST", "/labels") => Reply::ok(json!({"id": "Label_T", "name": "Werk", "type": "user"})),
        _ => Reply::ok(json!({})),
    }
}

fn message(id: &str, thread: &str) -> gn_core::types::MessageRow {
    gn_core::types::MessageRow {
        id: id.into(),
        thread_id: thread.into(),
        from: "s@x.com".into(),
        to: "a@x.com".into(),
        cc: String::new(),
        subject: "Hello".into(),
        date: 5,
        header_date: None,
        message_id_header: String::new(),
        references_header: String::new(),
        body_html: None,
        body_text: None,
        attachments: vec![],
        label_ids: vec!["INBOX".into()],
    }
}

#[test]
fn transferring_a_thread_enqueues_every_message_and_the_worker_copies_them() {
    let env = env(transfer_stub);
    let a = add_account(&env, "a@x.com");
    let b = add_account(&env, "b@x.com");
    seed_thread(&env, a, "t1", &["INBOX", "UNREAD"]);
    store(&env).upsert_messages(a, &[message("m1", "t1")]).unwrap();
    env.drain();

    env.backend.transfer_thread(a, "t1", b).unwrap();
    let queued = env.backend.list_transfers().unwrap();
    assert_eq!(queued.len(), 1);
    assert_eq!((queued[0].target_label_id.as_str(), queued[0].unread, queued[0].thread_subject.as_str()), ("INBOX", true, "Subject"));
    assert!(env.scopes().contains(&(StoreScope::Transfers, None)));

    // One drain of the worker: raw from the source, insert into the target.
    env.backend.shared.drain_transfers();
    let (subject, target) = env.wait_event(|e| match e {
        BackendEvent::TransferDone { subject, target_email } => Some((subject.clone(), target_email.clone())),
        _ => None,
    });
    assert_eq!((subject.as_str(), target.as_str()), ("Subject", "b@x.com"));
    assert!(env.backend.list_transfers().unwrap().is_empty());
    let insert = env.server.requests().into_iter().find(|r| r.method == "POST" && r.path() == "/messages").unwrap().json();
    assert_eq!(insert["labelIds"], json!(["INBOX", "UNREAD", "CATEGORY_PERSONAL"]));
    // The target inbox was refreshed once so the copy shows up quickly.
    assert_eq!(env.server.requests().iter().filter(|r| r.path() == "/threads" && r.target.contains("labelIds=INBOX")).count(), 1);
}

#[test]
fn transferring_a_thread_without_local_messages_fetches_it_first() {
    let env = env(|r| {
        if r.path() == "/threads/t1" {
            return Reply::ok(json!({"id": "t1", "messages": [{"id": "m1", "threadId": "t1", "labelIds": ["INBOX"],
                "payload": {"mimeType": "text/plain", "headers": [{"name": "Subject", "value": "Fetched"}]}}]}));
        }
        Reply::ok(json!({}))
    });
    let a = add_account(&env, "a@x.com");
    let b = add_account(&env, "b@x.com");
    env.backend.transfer_thread(a, "t1", b).unwrap();
    let queued = env.backend.list_transfers().unwrap();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].thread_subject, "Fetched");
}

#[test]
fn a_retried_or_discarded_transfer_broadcasts() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    let b = add_account(&env, "b@x.com");
    seed_thread(&env, a, "t1", &["INBOX"]);
    store(&env).upsert_messages(a, &[message("m1", "t1")]).unwrap();
    env.backend.transfer_thread(a, "t1", b).unwrap();
    let id = env.backend.list_transfers().unwrap()[0].id;
    store(&env).with_conn(|c| c.execute("UPDATE transfers SET state = 'failed'", [])).unwrap();
    env.drain();
    env.backend.retry_transfer(id).unwrap();
    assert_eq!(env.scopes(), [(StoreScope::Transfers, None)]);
    env.backend.discard_transfer(id).unwrap();
    assert_eq!(env.scopes(), [(StoreScope::Transfers, None)]);
}

#[test]
fn a_label_copy_resolves_the_target_label_and_enqueues_what_is_missing() {
    let env = env(transfer_stub);
    let a = add_account(&env, "a@x.com");
    let b = add_account(&env, "b@x.com");
    store(&env)
        .replace_labels(a, &[gn_store::LabelUpsert {
            id: "SRC".into(),
            name: "Werk".into(),
            kind: LabelType::User,
            color: Some("#4a86e8".into()),
            label_list_visibility: None,
            message_list_visibility: None,
        }])
        .unwrap();

    let preview = env.backend.preview_label_copy(a, "SRC", b).unwrap();
    assert_eq!(preview, LabelCopyPreview { total: 2, to_import: 2, to_apply: 0, skipped: 0 });

    assert_eq!(env.backend.start_label_copy(a, "SRC", "Werk", b).unwrap(), 2);
    let rows = env.backend.list_transfers().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.kind == TransferKind::Copy && r.target_label_id == "Label_T" && r.thread_subject == "Werk"));
    // The label was created on the target with the source's palette color, then resynced locally.
    let create = env.server.requests().into_iter().find(|r| r.method == "POST" && r.path() == "/labels").unwrap().json();
    assert_eq!(create["color"]["backgroundColor"], "#4a86e8");
    assert_eq!(env.backend.list_labels(b).unwrap()[0].id, "Label_T");
    // Starting again finds everything already queued: nothing new.
    assert_eq!(env.backend.start_label_copy(a, "SRC", "Werk", b).unwrap(), 0);
}

// --- caches ---------------------------------------------------------------------------------------

#[test]
fn contact_suggestions_are_cached_until_a_threads_broadcast_invalidates_them() {
    let env = env(quiet);
    let a = add_account(&env, "me@x.com");
    seed_thread(&env, a, "t1", &["INBOX"]);
    let mut m = message("m1", "t1");
    m.from = "Ann <ann@y.com>".into();
    store(&env).upsert_messages(a, &[m.clone()]).unwrap();
    let emails = |env: &Env| env.backend.suggest_contacts(a, "").unwrap().into_iter().map(|c| c.email).collect::<Vec<_>>();
    assert!(emails(&env).contains(&"ann@y.com".to_owned()));

    // New mail arrives: the cached aggregate does not see it...
    let mut m2 = message("m2", "t1");
    m2.from = "Zed <zed@y.com>".into();
    store(&env).upsert_messages(a, &[m2]).unwrap();
    assert!(!emails(&env).contains(&"zed@y.com".to_owned()));
    // ...until a threads change marks it stale.
    env.backend.shared.emit(StoreScope::Threads, Some(a));
    assert!(emails(&env).contains(&"zed@y.com".to_owned()));
}

#[test]
fn directory_search_ignores_short_queries_and_serves_cache_hits_without_the_network() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    assert!(env.backend.search_directory(a, " a ").unwrap().is_empty());
    let person = DirectoryPerson { name: Some("Ann".into()), email: "ann@x.com".into(), photo_url: None };
    env.backend.shared.caches.directory_put(a, "ann", vec![person.clone()], now_ms());
    assert_eq!(env.backend.search_directory(a, "  ANN ").unwrap(), [person]);
    assert_eq!(env.refresher.0.load(std::sync::atomic::Ordering::SeqCst), 0, "no token was even minted");
}

#[test]
fn avatars_from_disallowed_hosts_are_none_and_remembered() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    assert_eq!(env.backend.avatar_get(a, "https://evil.example.com/p.jpg").unwrap(), None);
    assert_eq!(env.backend.shared.caches.avatar_get(a, "https://evil.example.com/p.jpg"), Some(None));
}

#[test]
fn remote_images_from_local_addresses_are_refused() {
    let env = env(quiet);
    assert!(env.backend.fetch_remote_image("http://127.0.0.1:9/pixel.gif").is_err());
}

// --- Gmail settings parity -------------------------------------------------------------------------

fn settings_stub(r: &Recorded) -> Reply {
    match (r.method.as_str(), r.path()) {
        ("GET", "/settings/vacation") => Reply::ok(json!({"enableAutoReply": true, "responseSubject": "Away", "responseBodyPlainText": "Back soon"})),
        ("GET", "/settings/sendAs") => Reply::ok(json!({"sendAs": [
            {"sendAsEmail": "a@x.com", "isPrimary": true, "isDefault": true, "displayName": "A"},
            {"sendAsEmail": "alias@x.com", "verificationStatus": "accepted"}
        ]})),
        ("PUT", "/settings/sendAs/a%40x.com") | ("PATCH", "/settings/sendAs/a%40x.com") => {
            Reply::ok(json!({"sendAsEmail": "a@x.com", "isPrimary": true, "signature": "<b>sig</b>"}))
        }
        ("GET", "/settings/filters") => scope_denied(),
        _ => Reply::ok(json!({})),
    }
}

/// Gmail's answer for an account whose token lacks the settings scope.
fn scope_denied() -> Reply {
    Reply {
        status: 403,
        body: json!({"error": {"errors": [{"reason": "insufficientPermissions"}],
                               "message": "Request had insufficient authentication scopes."}}),
    }
}

#[test]
fn gmail_settings_run_server_first_and_cache_the_confirmed_values() {
    let env = env(settings_stub);
    let a = add_account(&env, "a@x.com");
    assert_eq!(env.backend.gmail_settings_scope_state(a).unwrap(), SettingsScopeState::Unknown);
    let SettingsOutcome::Value(v) = env.backend.get_vacation(a).unwrap() else { panic!("expected a value") };
    assert!(v.enabled);
    assert_eq!(v.subject, "Away");
    assert_eq!(env.backend.gmail_settings_scope_state(a).unwrap(), SettingsScopeState::Ok);

    // send-as is cached for the composer to open instantly / offline.
    assert!(env.backend.get_send_as_cache(a).unwrap().is_empty());
    let SettingsOutcome::Value(aliases) = env.backend.list_send_as(a).unwrap() else { panic!("expected aliases") };
    assert_eq!(aliases.len(), 2);
    assert_eq!(env.backend.get_send_as_cache(a).unwrap().len(), 2);

    // The signature is cached only after Gmail confirmed the write.
    assert_eq!(env.backend.get_signature_cache(a).unwrap(), None);
    env.backend.set_signature(a, "<b>sig</b>").unwrap();
    assert_eq!(env.backend.get_signature_cache(a).unwrap().as_deref(), Some("<b>sig</b>"));
}

#[test]
fn an_insufficient_scope_is_a_typed_outcome_not_an_error() {
    let env = env(settings_stub);
    let a = add_account(&env, "a@x.com");
    assert_eq!(env.backend.list_filters(a).unwrap(), SettingsOutcome::ScopeError);
    assert_eq!(env.backend.gmail_settings_scope_state(a).unwrap(), SettingsScopeState::Insufficient);
}

// --- notifications & events --------------------------------------------------------------------------

fn fresh_mail(thread: &str) -> NewInboxMessage {
    NewInboxMessage {
        thread_id: thread.into(),
        message_id: "m1".into(),
        from: "Bob <bob@y.com>".into(),
        subject: "Hi".into(),
        snippet: "hello".into(),
        date: now_ms(),
        label_ids: vec!["INBOX".into()],
    }
}

#[test]
fn a_clicked_toast_raises_the_window_and_opens_the_thread_by_default() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    let account = env.backend.list_accounts().unwrap().remove(0);
    env.drain();
    env.backend.shared.notifier.notify(&account, &[fresh_mail("t7")]);
    assert_eq!(env.toaster.shown.lock().len(), 1);
    assert_eq!(env.toaster.shown.lock()[0].0.title, "Bob <bob@y.com> — a@x.com");
    let click = env.toaster.shown.lock()[0].1.clone();
    click();
    let events = env.drain();
    assert_eq!(events[0], BackendEvent::NotificationSound(NotifySoundId::Chime));
    assert!(events.contains(&BackendEvent::FocusWindow));
    assert!(events.contains(&BackendEvent::OpenThread { account_id: a, thread_id: "t7".into() }));
}

#[test]
fn with_notif_click_focus_a_click_only_raises_the_window_read_at_click_time() {
    let env = env(quiet);
    add_account(&env, "a@x.com");
    let account = env.backend.list_accounts().unwrap().remove(0);
    env.backend.shared.notifier.notify(&account, &[fresh_mail("t7")]);
    // The setting flips after the toast is already on screen.
    let s = Settings { notif_click: NotifClick::Focus, ..Settings::default() };
    store(&env).set_settings(&s).unwrap();
    env.drain();
    let click = env.toaster.shown.lock()[0].1.clone();
    click();
    assert_eq!(env.drain(), [BackendEvent::FocusWindow]);
}

#[test]
fn dnd_and_a_muted_account_silence_the_toast_and_the_sound() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    let s = Settings { dnd: true, ..Settings::default() };
    store(&env).set_settings(&s).unwrap();
    let account = env.backend.list_accounts().unwrap().remove(0);
    env.drain();
    env.backend.shared.notifier.notify(&account, &[fresh_mail("t1")]);
    assert!(env.toaster.shown.lock().is_empty());

    store(&env).set_settings(&Settings::default()).unwrap();
    env.backend.set_muted(a, true).unwrap();
    let muted = env.backend.list_accounts().unwrap().remove(0);
    env.drain();
    env.backend.shared.notifier.notify(&muted, &[fresh_mail("t2")]);
    assert!(env.toaster.shown.lock().is_empty());
    assert!(env.drain().is_empty());
}

#[test]
fn a_woken_snooze_notifies_like_new_mail_from_snoozed() {
    let env = env(quiet);
    let a = add_account(&env, "a@x.com");
    seed_thread(&env, a, "t1", &["UNREAD"]);
    store(&env).add_snooze(a, "t1", 1).unwrap(); // long overdue
    env.backend.start(); // the first pass wakes due snoozes
    wait_until(|| !env.toaster.shown.lock().is_empty());
    let toast = env.toaster.shown.lock()[0].0.clone();
    assert_eq!(toast.title, "⏰ Snoozed — a@x.com");
    assert_eq!(toast.body, "Subject\nis back in your inbox");
    assert!(env.backend.list_snoozed(a).unwrap().is_empty());
    assert!(thread_labels(&env, a, "t1").contains(&"INBOX".to_owned()));
}

#[test]
fn new_mail_found_by_a_sync_pass_notifies_and_plays_the_sound() {
    let env = env(|r| match r.path() {
        "/profile" => Reply::ok(json!({"emailAddress": "a@x.com", "historyId": "10"})),
        "/history" => Reply::ok(json!({"historyId": "12", "history": [
            {"id": "11", "messagesAdded": [{"message": {"id": "m9", "threadId": "t9", "labelIds": ["INBOX", "UNREAD"]}}]}
        ]})),
        "/threads/t9" => Reply::ok(json!({"id": "t9", "messages": [{
            "id": "m9", "threadId": "t9", "labelIds": ["INBOX", "UNREAD"], "snippet": "Lunch?",
            "internalDate": now_ms().to_string(),
            "payload": {"mimeType": "text/plain", "headers": [
                {"name": "From", "value": "Carol <carol@y.com>"}, {"name": "Subject", "value": "Lunch"}]}}]})),
        _ => Reply::ok(json!({})),
    });
    let a = add_account(&env, "a@x.com");
    store(&env).set_history_id(a, "5").unwrap();
    env.backend.start();
    wait_until(|| !env.toaster.shown.lock().is_empty());
    assert_eq!(env.toaster.shown.lock()[0].0.title, "Carol <carol@y.com> — a@x.com");
    let sound = env.wait_event(|e| match e {
        BackendEvent::NotificationSound(s) => Some(*s),
        _ => None,
    });
    assert_eq!(sound, NotifySoundId::Chime);
    assert!(store(&env).get_thread(a, "t9").unwrap().is_some());
}

#[test]
fn sync_now_wakes_the_loop_for_connected_accounts_only() {
    let env = env(|r| match r.path() {
        "/profile" => Reply::ok(json!({"emailAddress": "a@x.com", "historyId": "10"})),
        _ => Reply::ok(json!({})),
    });
    let a = add_account(&env, "a@x.com");
    let b = add_account(&env, "b@x.com");
    store(&env).set_connection_state(b, ConnectionState::ReconnectNeeded).unwrap();
    env.backend.sync_now().unwrap();
    wait_until(|| store(&env).get_sync_state(a).unwrap().history_id.is_some());
    assert_eq!(store(&env).get_sync_state(b).unwrap().history_id, None);
}

#[test]
fn a_later_launch_raises_the_window_and_opens_a_composer_for_its_mailto_link() {
    let env = env(quiet);
    assert!(env.backend.on_second_instance(&["app.exe", "mailto:bob@x.com?subject=Hi&body=yo"]));
    let events = env.drain();
    assert_eq!(events[0], BackendEvent::FocusWindow);
    let BackendEvent::MailtoSeed(seed) = &events[1] else { panic!("expected a seed, got {events:?}") };
    assert_eq!(seed.to.as_deref(), Some("bob@x.com"));
    assert_eq!(seed.subject.as_deref(), Some("Hi"));
    assert_eq!(seed.html.as_deref(), Some("yo"));

    // Without a mailto link it only raises the window.
    assert!(!env.backend.on_second_instance(&["app.exe"]));
    assert_eq!(env.drain(), [BackendEvent::FocusWindow]);
}

#[test]
fn the_launch_argv_seed_is_available_before_anyone_subscribes() {
    let seed = Backend::initial_mailto_seed(&["app.exe", "mailto:ann@x.com"]).unwrap();
    assert_eq!(seed.to.as_deref(), Some("ann@x.com"));
    assert!(Backend::initial_mailto_seed(&["app.exe"]).is_none());
}

#[test]
fn every_subscriber_gets_its_own_event_stream() {
    let env = env(quiet);
    let second = env.backend.subscribe();
    let a = add_account(&env, "a@x.com");
    env.backend.set_muted(a, true).unwrap();
    assert_eq!(env.drain().len(), 1);
    assert_eq!(second.try_iter().count(), 1);
}

#[test]
fn the_sender_pass_skips_accounts_that_need_reconnect() {
    let env = env(|r| if r.path() == "/messages/send" { Reply::ok(json!({"id": "x"})) } else { Reply::ok(json!({})) });
    let a = add_account(&env, "a@x.com");
    let b = add_account(&env, "b@x.com");
    for id in [a, b] {
        store(&env).enqueue(id, &payload(&format!("{}@x.com", if id == a { "a" } else { "b" })), 0, 0).unwrap();
    }
    store(&env).set_connection_state(b, ConnectionState::ReconnectNeeded).unwrap();
    env.backend.shared.process_outboxes(None);
    assert_eq!(env.server.count_path("/messages/send"), 1);
    assert_eq!(env.backend.list_outbox(b).unwrap().len(), 1);
}
