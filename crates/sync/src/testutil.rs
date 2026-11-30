//! Test-only helpers for gn-sync: an in-memory store, the Gmail API fixtures the
//! Electron tests share (`tests/fixtures/*.ts`), a std-only gate for
//! deterministic concurrency tests, a polling `wait_until`, and a recording
//! HTTP stub server (copied from gn-google's test utilities) for tests that
//! drive the real `GmailClient`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gn_core::types::ThreadRow;
use gn_google::b64::encode_base64url;
use gn_google::gmail::api_types::GmailApiThread;
use gn_store::Store;
use parking_lot::{Condvar, Mutex};
use serde_json::json;

pub fn store() -> Store {
    Store::open_in_memory().expect("open in-memory store")
}

pub fn account(store: &Store, email: &str) -> i64 {
    store.upsert_account(email, b"rt").expect("upsert account").id
}

pub fn thread(id: &str, last_message_at: i64, unread: bool, labels: &[&str]) -> ThreadRow {
    ThreadRow {
        id: id.into(),
        snippet: "s".into(),
        subject: "subj".into(),
        participants: "p".into(),
        last_message_at,
        unread,
        label_ids: labels.iter().map(|s| (*s).to_owned()).collect(),
    }
}

pub fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

/// Polls `cond` until it holds, panicking after 10 s.
pub fn wait_until(cond: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !cond() {
        assert!(Instant::now() < deadline, "condition not reached in time");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn b64(s: &str) -> String {
    encode_base64url(s.as_bytes())
}

/// `tests/fixtures/thread-metadata.ts`: one INBOX+UNREAD message, headers only.
pub fn thread_metadata() -> GmailApiThread {
    serde_json::from_value(json!({
        "id": "t1",
        "messages": [{
            "id": "m1", "threadId": "t1", "labelIds": ["INBOX", "UNREAD"], "snippet": "First message",
            "internalDate": "1720000000000",
            "payload": {
                "mimeType": "multipart/alternative",
                "headers": [
                    {"name": "From", "value": "\"Ada Lovelace\" <ada@example.com>"},
                    {"name": "To", "value": "luca.manuel@abovomaxlead.nl"},
                    {"name": "Subject", "value": "Quarterly numbers"},
                ],
            },
        }],
    }))
    .expect("fixture")
}

/// `tests/fixtures/thread-full.ts`: two messages with bodies and one attachment.
pub fn thread_full() -> GmailApiThread {
    serde_json::from_value(json!({
        "id": "t1",
        "messages": [
            {
                "id": "m1", "threadId": "t1", "labelIds": ["INBOX"], "snippet": "First message",
                "internalDate": "1720000000000",
                "payload": {
                    "mimeType": "multipart/alternative",
                    "headers": [
                        {"name": "From", "value": "\"Ada Lovelace\" <ada@example.com>"},
                        {"name": "To", "value": "luca.manuel@abovomaxlead.nl"},
                        {"name": "Subject", "value": "Quarterly numbers"},
                        {"name": "Message-ID", "value": "<msg-1@example.com>"},
                    ],
                    "parts": [
                        {"mimeType": "text/plain", "body": {"data": b64("Hello plain")}},
                        {"mimeType": "text/html", "body": {"data": b64("<p>Hello <b>html</b></p>")}},
                    ],
                },
            },
            {
                "id": "m2", "threadId": "t1", "labelIds": ["INBOX", "UNREAD"], "snippet": "Latest reply",
                "internalDate": "1720000100000",
                "payload": {
                    "mimeType": "multipart/mixed",
                    "headers": [
                        {"name": "From", "value": "bob@example.com"},
                        {"name": "To", "value": "\"Ada Lovelace\" <ada@example.com>"},
                        {"name": "Cc", "value": "luca.manuel@abovomaxlead.nl"},
                        {"name": "Subject", "value": "Re: Quarterly numbers"},
                        {"name": "Message-ID", "value": "<msg-2@example.com>"},
                        {"name": "References", "value": "<msg-1@example.com>"},
                        {"name": "Date", "value": "Tue, 03 Jul 2024 10:15:00 +0000"},
                    ],
                    "parts": [
                        {
                            "mimeType": "multipart/alternative",
                            "parts": [
                                {"mimeType": "text/plain", "body": {"data": b64("Reply plain")}},
                                {"mimeType": "text/html", "body": {"data": b64("<p>Reply html</p>")}},
                            ],
                        },
                        {
                            "mimeType": "application/pdf", "filename": "q3.pdf",
                            "body": {"attachmentId": "att-1", "size": 12345},
                        },
                    ],
                },
            },
        ],
    }))
    .expect("fixture")
}

/// A reusable std-only gate: `pass()` blocks until `open()` was called or a
/// `release_one()` token is available.
#[derive(Clone, Default)]
pub struct Gate(Arc<(Mutex<GateState>, Condvar)>);

#[derive(Default)]
struct GateState {
    open: bool,
    tokens: usize,
}

impl Gate {
    pub fn pass(&self) {
        let (lock, cv) = &*self.0;
        let mut st = lock.lock();
        while !st.open && st.tokens == 0 {
            cv.wait(&mut st);
        }
        if !st.open {
            st.tokens -= 1;
        }
    }

    pub fn open(&self) {
        let (lock, cv) = &*self.0;
        lock.lock().open = true;
        cv.notify_all();
    }

    pub fn release_one(&self) {
        let (lock, cv) = &*self.0;
        lock.lock().tokens += 1;
        cv.notify_all();
    }
}

// --- recording HTTP stub server (see gn-google's testutil) -------------------

#[derive(Debug, Clone)]
pub struct Recorded {
    pub method: String,
    /// Request target: path plus query string.
    pub target: String,
    pub body: String,
}

impl Recorded {
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).expect("request body is JSON")
    }
}

#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn json(status: u16, v: serde_json::Value) -> Self {
        Self { status, body: v.to_string().into_bytes() }
    }
}

type Handler = dyn Fn(&Recorded, usize) -> Reply + Send + Sync;

pub struct StubServer {
    pub url: String,
    requests: Arc<Mutex<Vec<Recorded>>>,
    stop: Arc<AtomicBool>,
    addr: std::net::SocketAddr,
}

impl StubServer {
    pub fn start(handler: impl Fn(&Recorded, usize) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind stub");
        let addr = listener.local_addr().unwrap();
        let requests: Arc<Mutex<Vec<Recorded>>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let handler: Arc<Handler> = Arc::new(handler);
        {
            let (requests, stop) = (requests.clone(), stop.clone());
            std::thread::spawn(move || {
                for conn in listener.incoming() {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(conn) = conn else { continue };
                    let (requests, handler) = (requests.clone(), handler.clone());
                    std::thread::spawn(move || serve(conn, &requests, handler.as_ref()));
                }
            });
        }
        Self { url: format!("http://{addr}"), requests, stop, addr }
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.requests.lock().clone()
    }
}

impl Drop for StubServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
    }
}

fn serve(conn: TcpStream, requests: &Mutex<Vec<Recorded>>, handler: &Handler) {
    let Ok(mut write) = conn.try_clone() else { return };
    let mut reader = BufReader::new(conn);
    let mut line = String::new();
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = line.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else { return };
    let (method, target) = (method.to_owned(), target.to_owned());
    let mut content_length = 0usize;
    loop {
        line.clear();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            content_length = v.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0u8; content_length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let rec = Recorded { method, target, body: String::from_utf8_lossy(&body).into_owned() };
    let index = {
        let mut all = requests.lock();
        all.push(rec.clone());
        all.len() - 1
    };
    let reply = handler(&rec, index);
    let head = format!(
        "HTTP/1.1 {} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reply.status,
        reply.body.len()
    );
    let _ = write.write_all(head.as_bytes());
    let _ = write.write_all(&reply.body);
    let _ = write.flush();
}

// --- fakes -------------------------------------------------------------------

use gn_google::GoogleResult;
use gn_google::error::GoogleError;

use crate::GmailApi;

/// A recording `ThreadActor`: logs `modify t1 +a,b -c`, `trash t1`, `untrash t1`,
/// `get t1` for every call, optionally failing them.
#[derive(Default)]
pub struct ActorFake {
    pub calls: Mutex<Vec<String>>,
    /// Fails every mutation with this error.
    pub fail_with: Mutex<Option<GoogleError>>,
    /// Fails mutations of these thread ids only.
    pub fail_ids: Mutex<Vec<String>>,
    /// What `get_thread_full` returns (untrash re-read).
    pub full: Mutex<Option<GmailApiThread>>,
}

impl ActorFake {
    pub fn failing(err: GoogleError) -> Self {
        Self { fail_with: Mutex::new(Some(err)), ..Self::default() }
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().clone()
    }

    fn record(&self, id: &str, call: String) -> GoogleResult<()> {
        self.calls.lock().push(call);
        if self.fail_ids.lock().iter().any(|f| f == id) {
            return Err(GoogleError::other("boom"));
        }
        match &*self.fail_with.lock() {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }
}

impl GmailApi for ActorFake {
    fn modify_thread(&self, id: &str, add: &[String], remove: &[String]) -> GoogleResult<()> {
        self.record(id, format!("modify {id} +{} -{}", add.join(","), remove.join(",")))
    }
    fn trash_thread(&self, id: &str) -> GoogleResult<()> {
        self.record(id, format!("trash {id}"))
    }
    fn untrash_thread(&self, id: &str) -> GoogleResult<()> {
        self.record(id, format!("untrash {id}"))
    }
    fn get_thread_full(&self, id: &str) -> GoogleResult<GmailApiThread> {
        self.calls.lock().push(format!("get {id}"));
        self.full.lock().clone().ok_or_else(|| GoogleError::other("no full thread configured"))
    }
}

/// The offline failure the TS tests throw: no HTTP answer at all.
pub fn offline() -> GoogleError {
    GoogleError::network("fetch failed: ENOTFOUND")
}

/// A store with one account `a@example.com` holding the inbox thread `t1`.
pub fn seeded() -> (Store, i64) {
    let s = store();
    let id = account(&s, "a@example.com");
    s.upsert_thread(id, &thread("t1", 1, true, &["INBOX", "UNREAD"])).unwrap();
    (s, id)
}
