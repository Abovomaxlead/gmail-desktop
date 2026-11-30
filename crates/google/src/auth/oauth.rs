//! Google OAuth 2.0 (PKCE) flow for Gmail account sign-in/reconnect: defines the
//! requested scopes, exchanges an authorization code or refresh token for
//! access tokens via Google's token endpoint, and runs the interactive consent
//! flow through a loopback HTTP listener on 127.0.0.1 (random port) plus the
//! system browser.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::Deserialize;

use super::pkce::{AuthUrlOptions, build_auth_url, challenge_from_verifier, generate_verifier};
use crate::error::{GoogleError, GoogleResult};
use crate::http::{Http, query};

// Space-delimited OAuth scope list. gmail.modify drives all mail features;
// gmail.settings.basic unlocks the Gmail settings tabs (vacation, filters,
// signature, imap/pop, language); directory.readonly powers Workspace
// directory autocomplete while composing; drive.metadata.readonly powers the
// compose "insert from Drive" picker, which only ever calls files.list for
// id/name/mimeType/modifiedTime/webViewLink/iconLink: deliberately NOT
// drive.readonly, which is on Google's restricted list and would let a stolen
// token exfiltrate the user's entire Drive. A future Drive feature that needs
// file content will have to widen this and ask everyone to reconnect;
// calendar.readonly powers the compose "propose times" free/busy lookup
// (read-only: nothing here creates or edits events). Existing account tokens
// predate the later scopes: settings calls 403 until the user reconnects
// (per-account banner), directory search silently degrades to no directory
// results, and Drive and Calendar calls return a scope error, until then.
pub const GMAIL_SCOPES: [&str; 5] = [
    "https://www.googleapis.com/auth/gmail.modify",
    "https://www.googleapis.com/auth/gmail.settings.basic",
    "https://www.googleapis.com/auth/directory.readonly",
    "https://www.googleapis.com/auth/drive.metadata.readonly",
    "https://www.googleapis.com/auth/calendar.readonly",
];

/// The scopes as the space-delimited string Google expects.
pub fn gmail_scope() -> String {
    GMAIL_SCOPES.join(" ")
}

const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const FLOW_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const TOKEN_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthClientConfig {
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    pub expires_in: u64,
}

/// Result of a completed interactive consent flow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthFlowTokens {
    pub refresh_token: String,
    pub access_token: String,
    pub expires_in: u64,
}

/// Anything that can mint an access token from a refresh token (the OAuth
/// client in production, a stub in token-provider tests).
pub trait TokenRefresher: Send + Sync {
    /// `Err` with kind `InvalidGrant` when Google says the refresh token is dead.
    fn refresh_access_token(&self, refresh_token: &str) -> GoogleResult<TokenResponse>;
}

pub struct OAuthClient {
    cfg: OAuthClientConfig,
    token_url: String,
    http: Http,
}

impl OAuthClient {
    pub fn new(cfg: OAuthClientConfig) -> Self {
        Self { cfg, token_url: TOKEN_URL.to_owned(), http: Http::new(TOKEN_TIMEOUT) }
    }

    /// Point at a different token endpoint (tests).
    pub fn with_token_url(mut self, url: impl Into<String>) -> Self {
        self.token_url = url.into();
        self
    }

    pub fn config(&self) -> &OAuthClientConfig {
        &self.cfg
    }

    pub fn exchange_code(&self, code: &str, verifier: &str, redirect_uri: &str) -> GoogleResult<TokenResponse> {
        self.token_request(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", redirect_uri),
            ("client_id", &self.cfg.client_id),
            ("client_secret", &self.cfg.client_secret),
        ])
    }

    fn token_request(&self, params: &[(&str, &str)]) -> GoogleResult<TokenResponse> {
        let body = query(params.iter().copied()).into_bytes();
        let res = self.http.send(
            "POST",
            &self.token_url,
            None,
            Some(("application/x-www-form-urlencoded", body)),
        )?;
        let raw = res.text();
        let snippet = || raw.chars().take(200).collect::<String>();
        let parsed: Result<serde_json::Value, _> = serde_json::from_str(&raw);
        let Ok(json) = parsed else {
            return Err(if res.ok() {
                GoogleError::other(format!("token endpoint returned an unparseable response: {}", snippet()))
            } else {
                GoogleError::http(res.status, format!("token endpoint returned {}: {}", res.status, snippet()))
            });
        };
        if !res.ok() {
            let error = json.get("error").and_then(|e| e.as_str());
            if error == Some("invalid_grant") {
                return Err(GoogleError::invalid_grant());
            }
            return Err(GoogleError::http(
                res.status,
                format!("token endpoint returned {}: {}", res.status, error.unwrap_or("unknown error")),
            ));
        }
        serde_json::from_value(json)
            .map_err(|_| GoogleError::other(format!("token endpoint returned an unparseable response: {}", snippet())))
    }

    /// Run the interactive consent flow: loopback listener, system browser,
    /// code exchange. `login_hint` pre-selects the account (reconnect).
    pub fn run_auth_flow(&self, login_hint: Option<&str>) -> GoogleResult<AuthFlowTokens> {
        self.run_auth_flow_with(login_hint, open_system_browser, FLOW_TIMEOUT)
    }

    /// Like [`run_auth_flow`](Self::run_auth_flow) with an injectable browser
    /// launcher and timeout.
    pub fn run_auth_flow_with(
        &self,
        login_hint: Option<&str>,
        open_browser: impl FnOnce(&str) -> Result<(), String>,
        timeout: Duration,
    ) -> GoogleResult<AuthFlowTokens> {
        let verifier = generate_verifier();
        let (code, redirect_uri) = capture_auth_code(
            &self.cfg.client_id,
            &challenge_from_verifier(&verifier),
            login_hint,
            open_browser,
            timeout,
        )?;
        let tokens = self.exchange_code(&code, &verifier, &redirect_uri)?;
        let Some(refresh_token) = tokens.refresh_token else {
            return Err(GoogleError::other(
                "Google did not return a refresh token — remove the app at myaccount.google.com/permissions and retry",
            ));
        };
        Ok(AuthFlowTokens { refresh_token, access_token: tokens.access_token, expires_in: tokens.expires_in })
    }
}

impl TokenRefresher for OAuthClient {
    fn refresh_access_token(&self, refresh_token: &str) -> GoogleResult<TokenResponse> {
        self.token_request(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", &self.cfg.client_id),
            ("client_secret", &self.cfg.client_secret),
        ])
    }
}

fn open_system_browser(url: &str) -> Result<(), String> {
    open::that_detached(url).map_err(|e| e.to_string())
}

const SIGNED_IN_PAGE: &str = "<h1>Signed in — you can close this tab and return to Gmail.</h1>";

/// Listen on a random loopback port, send the user to Google, and wait for the
/// redirect carrying `?code=`. Returns `(code, redirect_uri)`.
fn capture_auth_code(
    client_id: &str,
    challenge: &str,
    login_hint: Option<&str>,
    open_browser: impl FnOnce(&str) -> Result<(), String>,
    timeout: Duration,
) -> GoogleResult<(String, String)> {
    let server_err = |e: std::io::Error| GoogleError::other(format!("OAuth loopback server error: {e}"));
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(server_err)?;
    listener.set_nonblocking(true).map_err(server_err)?;
    let port = listener.local_addr().map_err(server_err)?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let auth_url = build_auth_url(&AuthUrlOptions {
        client_id,
        redirect_uri: &redirect_uri,
        challenge,
        scope: &gmail_scope(),
        login_hint,
    });
    open_browser(&auth_url).map_err(|e| GoogleError::other(format!("Could not open the system browser: {e}")))?;

    let (tx, rx) = mpsc::channel::<Result<String, String>>();
    let deadline = Instant::now() + timeout;
    loop {
        match rx.try_recv() {
            Ok(Ok(code)) => return Ok((code, redirect_uri)),
            Ok(Err(reason)) => return Err(GoogleError::other(format!("OAuth consent failed: {reason}"))),
            Err(_) => {}
        }
        if Instant::now() >= deadline {
            return Err(GoogleError::other("OAuth flow timed out after 5 minutes"));
        }
        match listener.accept() {
            Ok((stream, _)) => {
                let tx = tx.clone();
                std::thread::spawn(move || handle_connection(stream, &tx));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(25)),
            Err(e) => return Err(server_err(e)),
        }
    }
}

/// Serve one loopback connection. Anything but `/callback` gets a 404 and does
/// not end the flow (favicon probes, port scanners); `/callback` ends it.
fn handle_connection(mut stream: TcpStream, tx: &mpsc::Sender<Result<String, String>>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut head = Vec::new();
    let mut chunk = [0u8; 1024];
    while head.len() < 16 * 1024 && !head.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => head.extend_from_slice(&chunk[..n]),
        }
    }
    let head = String::from_utf8_lossy(&head);
    let target = head.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/");
    let Some(url) = url::Url::parse("http://127.0.0.1").ok().and_then(|b| b.join(target).ok()) else {
        return;
    };
    if url.path() != "/callback" {
        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    let param = |name: &str| url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        SIGNED_IN_PAGE.len(),
        SIGNED_IN_PAGE
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
    let outcome = match param("code").filter(|c| !c.is_empty()) {
        Some(code) => Ok(code),
        None => Err(param("error").unwrap_or_else(|| "no code returned".to_owned())),
    };
    let _ = tx.send(outcome);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;
    use crate::testutil::{Reply, StubServer};
    use serde_json::json;

    fn cfg() -> OAuthClientConfig {
        OAuthClientConfig { client_id: "cid".into(), client_secret: "sec".into() }
    }

    fn client(server: &StubServer) -> OAuthClient {
        OAuthClient::new(cfg()).with_token_url(format!("{}/token", server.url))
    }

    fn form(body: &str) -> std::collections::HashMap<String, String> {
        url::form_urlencoded::parse(body.as_bytes()).map(|(k, v)| (k.into_owned(), v.into_owned())).collect()
    }

    #[test]
    fn exchange_code_posts_code_verifier_and_client_credentials() {
        let server = StubServer::script(vec![Reply::json(
            200,
            json!({"access_token": "at", "refresh_token": "rt", "expires_in": 3599}),
        )]);
        let t = client(&server).exchange_code("the-code", "the-verifier", "http://127.0.0.1:1234/callback").unwrap();
        assert_eq!(t.access_token, "at");
        assert_eq!(t.refresh_token.as_deref(), Some("rt"));
        let req = &server.requests()[0];
        assert_eq!(req.path(), "/token");
        assert_eq!(req.method, "POST");
        assert_eq!(req.header("content-type"), Some("application/x-www-form-urlencoded"));
        let f = form(&req.body);
        assert_eq!(f["grant_type"], "authorization_code");
        assert_eq!(f["code"], "the-code");
        assert_eq!(f["code_verifier"], "the-verifier");
        assert_eq!(f["redirect_uri"], "http://127.0.0.1:1234/callback");
        assert_eq!(f["client_id"], "cid");
        assert_eq!(f["client_secret"], "sec");
    }

    #[test]
    fn refresh_posts_the_refresh_token() {
        let server = StubServer::script(vec![Reply::json(200, json!({"access_token": "at2", "expires_in": 3599}))]);
        let t = client(&server).refresh_access_token("rt-1").unwrap();
        assert_eq!(t.access_token, "at2");
        assert_eq!(t.refresh_token, None);
        let f = form(&server.requests()[0].body);
        assert_eq!(f["grant_type"], "refresh_token");
        assert_eq!(f["refresh_token"], "rt-1");
    }

    #[test]
    fn invalid_grant_is_detected() {
        let server = StubServer::script(vec![Reply::json(400, json!({"error": "invalid_grant"}))]);
        let e = client(&server).refresh_access_token("expired").unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidGrant);
    }

    #[test]
    fn other_token_errors_carry_the_status() {
        let server = StubServer::script(vec![Reply::json(500, json!({"error": "internal_failure"}))]);
        let e = client(&server).refresh_access_token("rt").unwrap_err();
        assert_ne!(e.kind, ErrorKind::InvalidGrant);
        assert_eq!(e.status, Some(500));
        assert!(e.message.contains("500"));
        assert!(e.is_transient());
    }

    #[test]
    fn non_json_error_response_is_a_descriptive_error() {
        let server = StubServer::script(vec![Reply::text(502, "<html>Bad Gateway</html>")]);
        let e = client(&server).refresh_access_token("rt").unwrap_err();
        assert!(e.message.contains("502"), "{}", e.message);
        assert!(e.message.contains("Bad Gateway"));
    }

    #[test]
    fn scopes_cover_mail_settings_directory_drive_and_calendar() {
        assert_eq!(
            GMAIL_SCOPES,
            [
                "https://www.googleapis.com/auth/gmail.modify",
                "https://www.googleapis.com/auth/gmail.settings.basic",
                "https://www.googleapis.com/auth/directory.readonly",
                "https://www.googleapis.com/auth/drive.metadata.readonly",
                "https://www.googleapis.com/auth/calendar.readonly",
            ]
        );
        assert_eq!(gmail_scope(), GMAIL_SCOPES.join(" "));
    }

    /// Plays the browser: parse the redirect_uri out of the consent URL and
    /// hit it with `suffix` appended.
    fn browser(suffix: &'static str, hint: Option<&'static str>) -> impl FnOnce(&str) -> Result<(), String> {
        move |auth_url| {
            let u = url::Url::parse(auth_url).unwrap();
            let p: std::collections::HashMap<_, _> = u.query_pairs().collect();
            assert_eq!(p["client_id"], "cid");
            assert_eq!(p.get("login_hint").map(|h| h.as_ref()), hint);
            let target = format!("{}{}", p["redirect_uri"], suffix);
            std::thread::spawn(move || {
                let http = Http::new(Duration::from_secs(5));
                let _ = http.get(&target, None);
            });
            Ok(())
        }
    }

    #[test]
    fn loopback_flow_exchanges_the_captured_code() {
        let server = StubServer::script(vec![Reply::json(
            200,
            json!({"access_token": "at", "refresh_token": "rt", "expires_in": 3600}),
        )]);
        let tokens = client(&server)
            .run_auth_flow_with(Some("a@example.com"), browser("?code=CODE-1", Some("a@example.com")), Duration::from_secs(10))
            .unwrap();
        assert_eq!(
            tokens,
            AuthFlowTokens { refresh_token: "rt".into(), access_token: "at".into(), expires_in: 3600 }
        );
        let f = form(&server.requests()[0].body);
        assert_eq!(f["code"], "CODE-1");
        assert!(f["redirect_uri"].starts_with("http://127.0.0.1:"));
        assert!(f["redirect_uri"].ends_with("/callback"));
    }

    #[test]
    fn loopback_flow_ignores_other_paths_until_the_callback() {
        let server = StubServer::script(vec![Reply::json(
            200,
            json!({"access_token": "at", "refresh_token": "rt", "expires_in": 3600}),
        )]);
        let open = |auth_url: &str| {
            let u = url::Url::parse(auth_url).unwrap();
            let redirect = u.query_pairs().find(|(k, _)| k == "redirect_uri").unwrap().1.into_owned();
            let base = redirect.trim_end_matches("/callback").to_owned();
            std::thread::spawn(move || {
                let http = Http::new(Duration::from_secs(5));
                let favicon = http.get(&format!("{base}/favicon.ico"), None).unwrap();
                assert_eq!(favicon.status, 404);
                let _ = http.get(&format!("{base}/callback?code=late"), None);
            });
            Ok(())
        };
        let tokens = client(&server).run_auth_flow_with(None, open, Duration::from_secs(10)).unwrap();
        assert_eq!(tokens.refresh_token, "rt");
        assert_eq!(form(&server.requests()[0].body)["code"], "late");
    }

    #[test]
    fn consent_error_is_reported() {
        let server = StubServer::script(vec![Reply::status(500)]);
        let e = client(&server)
            .run_auth_flow_with(None, browser("?error=access_denied", None), Duration::from_secs(10))
            .unwrap_err();
        assert_eq!(e.message, "OAuth consent failed: access_denied");
        assert_eq!(server.count(), 0);
    }

    #[test]
    fn missing_refresh_token_is_an_error() {
        let server = StubServer::script(vec![Reply::json(200, json!({"access_token": "at", "expires_in": 1}))]);
        let e = client(&server)
            .run_auth_flow_with(None, browser("?code=c", None), Duration::from_secs(10))
            .unwrap_err();
        assert!(e.message.contains("refresh token"));
    }

    #[test]
    fn flow_times_out_when_nobody_answers() {
        let server = StubServer::script(vec![Reply::status(500)]);
        let e = client(&server)
            .run_auth_flow_with(None, |_| Ok(()), Duration::from_millis(150))
            .unwrap_err();
        assert!(e.message.contains("timed out"));
    }

    #[test]
    fn browser_launch_failure_is_reported() {
        let server = StubServer::script(vec![Reply::status(500)]);
        let e = client(&server)
            .run_auth_flow_with(None, |_| Err("no browser".into()), Duration::from_secs(1))
            .unwrap_err();
        assert_eq!(e.message, "Could not open the system browser: no browser");
    }
}
