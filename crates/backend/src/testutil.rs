//! Test-only helpers for gn-backend: a recording HTTP stub standing in for the
//! Gmail API, fake auth / OS / toast collaborators, and an `Env` that builds a
//! fully wired [`Backend`] in a throwaway data dir.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::Result;
use crossbeam_channel::Receiver;
use gn_core::BackendEvent;
use gn_core::types::StoreScope;
use gn_google::GoogleResult;
use gn_google::auth::{AuthFlowTokens, PlaintextCipher, TokenRefresher, TokenResponse};
use gn_google::error::GoogleError;
use gn_sync::SyncLoopConfig;
use parking_lot::Mutex;

use crate::backend::Backend;
use crate::clients::AuthDriver;
use crate::notify::{ClickFn, ToastContent, Toaster};
use crate::options::{BackendOptions, Overrides};
use crate::os::OsIntegration;

// --- recording HTTP stub -----------------------------------------------------

#[derive(Debug, Clone)]
pub struct Recorded {
    pub method: String,
    pub target: String,
    pub body: String,
}

impl Recorded {
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).unwrap_or(serde_json::Value::Null)
    }
}

pub struct Reply {
    pub status: u16,
    pub body: serde_json::Value,
}

impl Reply {
    pub fn ok(body: serde_json::Value) -> Self {
        Self { status: 200, body }
    }

    pub fn status(status: u16) -> Self {
        Self { status, body: serde_json::json!({"error": status}) }
    }
}

type Handler = dyn Fn(&Recorded) -> Reply + Send + Sync;

pub struct StubServer {
    pub url: String,
    requests: Arc<Mutex<Vec<Recorded>>>,
    stop: Arc<AtomicBool>,
    addr: std::net::SocketAddr,
}

impl StubServer {
    pub fn start(handler: impl Fn(&Recorded) -> Reply + Send + Sync + 'static) -> Self {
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

    pub fn count_path(&self, path: &str) -> usize {
        self.requests.lock().iter().filter(|r| r.path() == path).count()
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
    requests.lock().push(rec.clone());
    let reply = handler(&rec);
    let payload = reply.body.to_string();
    let head = format!(
        "HTTP/1.1 {} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reply.status,
        payload.len()
    );
    let _ = write.write_all(head.as_bytes());
    let _ = write.write_all(payload.as_bytes());
    let _ = write.flush();
}

// --- fakes -------------------------------------------------------------------

#[derive(Default)]
pub struct FakeAuth {
    pub flow: Mutex<Option<GoogleResult<AuthFlowTokens>>>,
    pub email: Mutex<Option<GoogleResult<String>>>,
    pub hints: Mutex<Vec<Option<String>>>,
}

impl FakeAuth {
    pub fn will_sign_in(&self, email: &str, refresh_token: &str) {
        *self.flow.lock() = Some(Ok(AuthFlowTokens {
            refresh_token: refresh_token.into(),
            access_token: "at-flow".into(),
            expires_in: 3600,
        }));
        *self.email.lock() = Some(Ok(email.into()));
    }

    pub fn will_fail(&self, message: &str) {
        *self.flow.lock() = Some(Err(GoogleError::other(message)));
    }
}

impl AuthDriver for FakeAuth {
    fn run_flow(&self, login_hint: Option<&str>) -> GoogleResult<AuthFlowTokens> {
        self.hints.lock().push(login_hint.map(str::to_owned));
        self.flow.lock().clone().unwrap_or_else(|| Err(GoogleError::other("no flow scripted")))
    }

    fn fetch_email(&self, _access_token: &str) -> GoogleResult<String> {
        self.email.lock().clone().unwrap_or_else(|| Err(GoogleError::other("no email scripted")))
    }
}

/// Counts refreshes; every token is `tok-<n>`.
#[derive(Default)]
pub struct FakeRefresher(pub AtomicUsize);

impl TokenRefresher for FakeRefresher {
    fn refresh_access_token(&self, _refresh_token: &str) -> GoogleResult<TokenResponse> {
        let n = self.0.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(TokenResponse { access_token: format!("tok-{n}"), refresh_token: None, expires_in: 3600 })
    }
}

#[derive(Default)]
pub struct FakeOs {
    pub auto_start_calls: Mutex<Vec<bool>>,
    pub default_app: AtomicBool,
}

impl OsIntegration for FakeOs {
    fn apply_auto_start(&self, enabled: bool) -> Result<()> {
        self.auto_start_calls.lock().push(enabled);
        Ok(())
    }

    fn is_default_mail_app(&self) -> Result<bool> {
        Ok(self.default_app.load(Ordering::SeqCst))
    }

    fn set_default_mail_app(&self) -> Result<bool> {
        self.default_app.store(true, Ordering::SeqCst);
        Ok(true)
    }
}

#[derive(Default)]
pub struct FakeToaster {
    pub shown: Mutex<Vec<(ToastContent, ClickFn)>>,
}

impl Toaster for FakeToaster {
    fn show(&self, content: &ToastContent, on_click: ClickFn) {
        self.shown.lock().push((content.clone(), on_click));
    }
}

// --- a wired backend ---------------------------------------------------------

pub struct Env {
    pub backend: Arc<Backend>,
    pub events: Receiver<BackendEvent>,
    pub server: StubServer,
    pub toaster: Arc<FakeToaster>,
    pub os: Arc<FakeOs>,
    pub auth: Arc<FakeAuth>,
    pub refresher: Arc<FakeRefresher>,
    dir: PathBuf,
}

impl Drop for Env {
    fn drop(&mut self) {
        self.backend.shutdown();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A backend over a fresh data dir whose Gmail API is `handler`. Sync passes only
/// happen when a test calls `backend.start()` / `sync_now()` (long intervals).
pub fn env(handler: impl Fn(&Recorded) -> Reply + Send + Sync + 'static) -> Env {
    env_with(handler, None)
}

/// Like [`env`] but the Gmail API root can be pointed elsewhere (e.g. a closed port for "offline").
pub fn env_with(handler: impl Fn(&Recorded) -> Reply + Send + Sync + 'static, base_url: Option<&str>) -> Env {
    let dir = std::env::temp_dir().join(format!("gn-backend-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
    let server = StubServer::start(handler);
    let (toaster, os, auth, refresher) =
        (Arc::new(FakeToaster::default()), Arc::new(FakeOs::default()), Arc::new(FakeAuth::default()), Arc::new(FakeRefresher::default()));
    let mut opts = BackendOptions::with_data_dir(&dir);
    opts.oauth_dirs = vec![];
    opts.overrides = Overrides {
        cipher: Some(Arc::new(PlaintextCipher)),
        auth: Some(auth.clone()),
        refresher: Some(refresher.clone()),
        gmail_base_url: Some(base_url.map_or_else(|| server.url.clone(), str::to_owned)),
        toaster: Some(toaster.clone()),
        os: Some(os.clone()),
        sync: Some(SyncLoopConfig {
            delta_interval: Duration::from_secs(3600),
            backfill_gap: Duration::from_millis(10),
        }),
    };
    let backend = Backend::open(opts).expect("open backend");
    let events = gn_core::MailBackend::subscribe(backend.as_ref());
    Env { backend, events, server, toaster, os, auth, refresher, dir }
}

/// A handler that answers every request with `{}` / 200.
pub fn quiet(_: &Recorded) -> Reply {
    Reply::ok(serde_json::json!({}))
}

impl Env {
    /// Drains the events queued so far.
    pub fn drain(&self) -> Vec<BackendEvent> {
        self.events.try_iter().collect()
    }

    pub fn scopes(&self) -> Vec<(StoreScope, Option<i64>)> {
        self.drain()
            .into_iter()
            .filter_map(|e| match e {
                BackendEvent::StoreChanged(ev) => Some((ev.scope, ev.account_id)),
                _ => None,
            })
            .collect()
    }

    /// Waits for an event matching `pick`, dropping everything before it.
    pub fn wait_event<T>(&self, pick: impl Fn(&BackendEvent) -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let ev = self.events.recv_timeout(left).expect("expected event did not arrive");
            if let Some(found) = pick(&ev) {
                return found;
            }
        }
    }
}

pub fn wait_until(cond: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !cond() {
        assert!(Instant::now() < deadline, "condition not reached in time");
        std::thread::sleep(Duration::from_millis(10));
    }
}
