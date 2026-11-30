//! Test-only helpers: a tiny threaded HTTP/1.1 stub server on 127.0.0.1 that
//! records every request and answers from a closure, plus a scripted
//! `TokenSource`. Lets client tests run against a real socket with no network.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::Mutex;

use crate::error::GoogleResult;
use crate::gmail::client::TokenSource;

#[derive(Debug, Clone)]
pub struct Recorded {
    pub method: String,
    /// Request target: path plus query string.
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Recorded {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }

    /// A decoded query parameter (form decoding, so `+` is a space).
    pub fn param(&self, key: &str) -> Option<String> {
        let (_, q) = self.target.split_once('?')?;
        url::form_urlencoded::parse(q.as_bytes()).find(|(k, _)| k == key).map(|(_, v)| v.into_owned())
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).expect("request body is JSON")
    }
}

#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    pub content_type: String,
}

impl Reply {
    pub fn json(status: u16, v: serde_json::Value) -> Self {
        Self { status, body: v.to_string().into_bytes(), content_type: "application/json".into() }
    }

    pub fn status(status: u16) -> Self {
        Self { status, body: Vec::new(), content_type: "application/json".into() }
    }

    pub fn text(status: u16, body: &str) -> Self {
        Self { status, body: body.as_bytes().to_vec(), content_type: "text/plain".into() }
    }

    pub fn bytes(status: u16, content_type: &str, body: &[u8]) -> Self {
        Self { status, body: body.to_vec(), content_type: content_type.into() }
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
    /// Serve `handler(request, index_of_request)` for every request.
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

    /// Answer the n-th request with `replies[n]`, repeating the last one.
    pub fn script(replies: Vec<Reply>) -> Self {
        Self::start(move |_, i| replies[i.min(replies.len() - 1)].clone())
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.requests.lock().clone()
    }

    pub fn count(&self) -> usize {
        self.requests.lock().len()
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
    let mut headers = Vec::new();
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
        if let Some((k, v)) = l.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            }
            headers.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }
    let mut body = vec![0u8; content_length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let rec = Recorded { method, target, headers, body: String::from_utf8_lossy(&body).into_owned() };
    let index = {
        let mut all = requests.lock();
        all.push(rec.clone());
        all.len() - 1
    };
    let reply = handler(&rec, index);
    let head = format!(
        "HTTP/1.1 {} X\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reply.status,
        reply.content_type,
        reply.body.len()
    );
    let _ = write.write_all(head.as_bytes());
    let _ = write.write_all(&reply.body);
    let _ = write.flush();
}

/// A `TokenSource` handing out `tokens[0]`, then `tokens[1]`, ... on each
/// forced refresh (mirrors the vitest `tokens()` helper).
pub struct ScriptedTokens {
    list: Vec<String>,
    index: Mutex<usize>,
}

impl ScriptedTokens {
    pub fn new(list: &[&str]) -> Arc<Self> {
        Arc::new(Self { list: list.iter().map(|s| (*s).to_owned()).collect(), index: Mutex::new(0) })
    }
}

impl TokenSource for ScriptedTokens {
    fn access_token(&self, force: bool) -> GoogleResult<String> {
        let mut i = self.index.lock();
        if force {
            *i += 1;
        }
        Ok(self.list[(*i).min(self.list.len() - 1)].clone())
    }
}
