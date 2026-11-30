//! Low-level blocking HTTP client for the Gmail REST API. `GmailClient` wraps
//! `ureq` with bearer-token auth, automatic 401 → token-refresh → retry,
//! exponential backoff on 429/5xx responses, and typed errors (`GoogleError`);
//! its crate-private `request*` helpers are reused by `GmailSettingsClient`.
//! Exposes typed methods for threads, messages, labels, drafts, history,
//! sending, and attachments.

use std::sync::Arc;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::api_types::{
    GmailApiDraft, GmailApiLabel, GmailApiThread, GmailAttachmentBody, GmailDraftStub, GmailHistoryResponse,
    GmailIdResponse, GmailLabelBody, GmailLabelPatch, GmailMessageStub, GmailProfile, GmailRawMessage,
    GmailThreadStub, GmailWatchResponse,
};
use crate::b64::decode_lenient;
use crate::error::{GoogleError, GoogleResult};
use crate::http::{Http, query};

pub const GMAIL_BASE_URL: &str = "https://gmail.googleapis.com/gmail/v1/users/me";
const MAX_ATTEMPTS: u32 = 4;
const RETRYABLE: [u16; 4] = [429, 500, 502, 503];
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

/// Source of access tokens for one account. `force = true` means the last token
/// was rejected (401): mint a fresh one.
pub trait TokenSource: Send + Sync {
    fn access_token(&self, force: bool) -> GoogleResult<String>;
}

/// A fixed token (right after the consent flow, before an account exists).
pub struct StaticToken(pub String);

impl TokenSource for StaticToken {
    fn access_token(&self, _force: bool) -> GoogleResult<String> {
        Ok(self.0.clone())
    }
}

#[derive(Debug, Clone, Default)]
pub struct ThreadListOptions {
    pub label_ids: Vec<String>,
    pub q: Option<String>,
    /// Defaults to 50.
    pub max_results: Option<u32>,
    pub page_token: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct MessageListOptions {
    pub label_ids: Vec<String>,
    /// Defaults to 500.
    pub max_results: Option<u32>,
    pub page_token: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreadStubPage {
    pub threads: Vec<GmailThreadStub>,
    pub next_page_token: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MessageStubPage {
    pub messages: Vec<GmailMessageStub>,
    pub next_page_token: Option<String>,
}

type Sleeper = Arc<dyn Fn(Duration) + Send + Sync>;

#[derive(Clone)]
pub struct GmailClient {
    tokens: Arc<dyn TokenSource>,
    http: Http,
    base: String,
    sleep: Sleeper,
}

impl GmailClient {
    pub fn new(tokens: Arc<dyn TokenSource>) -> Self {
        Self {
            tokens,
            http: Http::new(REQUEST_TIMEOUT),
            base: GMAIL_BASE_URL.to_owned(),
            sleep: Arc::new(std::thread::sleep),
        }
    }

    /// Replace the API root (tests; no trailing slash).
    pub fn with_base_url(mut self, base: impl Into<String>) -> Self {
        self.base = base.into();
        self
    }

    /// Replace the backoff sleeper (tests).
    pub fn with_sleep(mut self, sleep: impl Fn(Duration) + Send + Sync + 'static) -> Self {
        self.sleep = Arc::new(sleep);
        self
    }

    /// One authorised API call with 401-refresh and 429/5xx-backoff. Returns the
    /// response text of a 2xx answer.
    pub(crate) fn request_text(&self, method: &str, path: &str, body: Option<Value>) -> GoogleResult<String> {
        let mut token = self.tokens.access_token(false)?;
        let mut refreshed = false;
        let payload = body.map(|b| b.to_string().into_bytes());
        let url = format!("{}{}", self.base, path);
        // Like the TS loop, a 401 retry consumes an attempt too.
        for attempt in 0..u32::MAX {
            let res = self.http.send(
                method,
                &url,
                Some(&token),
                payload.as_ref().map(|p| ("application/json", p.clone())),
            )?;
            if res.ok() {
                return Ok(res.text());
            }
            if res.status == 401 && !refreshed {
                refreshed = true;
                token = self.tokens.access_token(true)?;
                continue;
            }
            if RETRYABLE.contains(&res.status) && attempt < MAX_ATTEMPTS - 1 {
                (self.sleep)(Duration::from_millis(500 * 2u64.pow(attempt)));
                continue;
            }
            return Err(GoogleError::http(
                res.status,
                format!("Gmail API {method} {path} failed: {} {}", res.status, res.text()),
            ));
        }
        unreachable!("the retry loop only exits by return")
    }

    pub(crate) fn request<T: DeserializeOwned>(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> GoogleResult<T> {
        let text = self.request_text(method, path, body)?;
        let trimmed = text.trim();
        let parsed = if trimmed.is_empty() {
            // Empty 2xx body: behave like TS's `undefined`, and tolerate structs.
            serde_json::from_value(Value::Null).or_else(|_| serde_json::from_value(json!({})))
        } else {
            serde_json::from_str(trimmed)
        };
        parsed.map_err(|e| GoogleError::other(format!("Gmail API {method} {path}: unexpected response: {e}")))
    }

    /// For calls whose answer body is irrelevant (modify, delete, trash, ...).
    pub(crate) fn request_unit(&self, method: &str, path: &str, body: Option<Value>) -> GoogleResult<()> {
        self.request_text(method, path, body).map(|_| ())
    }

    pub fn get_profile(&self) -> GoogleResult<GmailProfile> {
        self.request("GET", "/profile", None)
    }

    pub fn list_history(&self, start_history_id: &str, page_token: Option<&str>) -> GoogleResult<GmailHistoryResponse> {
        let mut pairs = vec![("startHistoryId", start_history_id)];
        if let Some(pt) = page_token.filter(|p| !p.is_empty()) {
            pairs.push(("pageToken", pt));
        }
        self.request("GET", &format!("/history?{}", query(pairs)), None)
    }

    pub fn list_thread_stubs(&self, opts: &ThreadListOptions) -> GoogleResult<ThreadStubPage> {
        let max = opts.max_results.unwrap_or(50).to_string();
        let mut pairs: Vec<(&str, &str)> = opts.label_ids.iter().map(|l| ("labelIds", l.as_str())).collect();
        if let Some(q) = opts.q.as_deref().filter(|q| !q.is_empty()) {
            pairs.push(("q", q));
        }
        pairs.push(("maxResults", &max));
        if let Some(pt) = opts.page_token.as_deref().filter(|p| !p.is_empty()) {
            pairs.push(("pageToken", pt));
        }
        let r: Value = self.request("GET", &format!("/threads?{}", query(pairs)), None)?;
        Ok(ThreadStubPage {
            threads: field(&r, "threads")?,
            next_page_token: r.get("nextPageToken").and_then(Value::as_str).map(str::to_owned),
        })
    }

    pub fn list_message_stubs(&self, opts: &MessageListOptions) -> GoogleResult<MessageStubPage> {
        let max = opts.max_results.unwrap_or(500).to_string();
        let mut pairs: Vec<(&str, &str)> = opts.label_ids.iter().map(|l| ("labelIds", l.as_str())).collect();
        pairs.push(("maxResults", &max));
        if let Some(pt) = opts.page_token.as_deref().filter(|p| !p.is_empty()) {
            pairs.push(("pageToken", pt));
        }
        let r: Value = self.request("GET", &format!("/messages?{}", query(pairs)), None)?;
        Ok(MessageStubPage {
            messages: field(&r, "messages")?,
            next_page_token: r.get("nextPageToken").and_then(Value::as_str).map(str::to_owned),
        })
    }

    pub fn list_inbox_threads(&self, max_results: u32) -> GoogleResult<Vec<GmailThreadStub>> {
        Ok(self
            .list_thread_stubs(&ThreadListOptions {
                label_ids: vec!["INBOX".into()],
                max_results: Some(max_results),
                ..Default::default()
            })?
            .threads)
    }

    /// The raw RFC 822 message, base64url-encoded, as Gmail returns it.
    pub fn get_message_raw(&self, id: &str) -> GoogleResult<String> {
        let r: GmailRawMessage = self.request("GET", &format!("/messages/{id}?format=raw"), None)?;
        Ok(r.raw)
    }

    /// The attachment's base64url `data`.
    pub fn get_attachment(&self, message_id: &str, attachment_id: &str) -> GoogleResult<String> {
        let r: GmailAttachmentBody =
            self.request("GET", &format!("/messages/{message_id}/attachments/{attachment_id}"), None)?;
        Ok(r.data)
    }

    /// The attachment's decoded bytes.
    pub fn get_attachment_bytes(&self, message_id: &str, attachment_id: &str) -> GoogleResult<Vec<u8>> {
        Ok(decode_lenient(&self.get_attachment(message_id, attachment_id)?))
    }

    /// Insert a raw message; returns the new message id.
    pub fn insert_message(&self, raw: &str, label_ids: &[String]) -> GoogleResult<String> {
        // receivedTime (not dateHeader): cross-account copies must sort at the
        // top of the target inbox by insert time. The original Date header stays
        // in the raw MIME untouched, so it remains visible on the message itself.
        let r: GmailIdResponse = self.request(
            "POST",
            "/messages?internalDateSource=receivedTime",
            Some(json!({ "raw": raw, "labelIds": label_ids })),
        )?;
        Ok(r.id)
    }

    pub fn list_labels(&self) -> GoogleResult<Vec<GmailApiLabel>> {
        let r: Value = self.request("GET", "/labels", None)?;
        field(&r, "labels")
    }

    pub fn create_label(&self, body: &GmailLabelBody) -> GoogleResult<GmailApiLabel> {
        self.request("POST", "/labels", Some(to_json(body)))
    }

    pub fn update_label(&self, id: &str, body: &GmailLabelPatch) -> GoogleResult<GmailApiLabel> {
        self.request("PATCH", &format!("/labels/{id}"), Some(to_json(body)))
    }

    pub fn delete_label(&self, id: &str) -> GoogleResult<()> {
        self.request_unit("DELETE", &format!("/labels/{id}"), None)
    }

    pub fn list_drafts(&self) -> GoogleResult<Vec<GmailDraftStub>> {
        let r: Value = self.request("GET", "/drafts?maxResults=100", None)?;
        field(&r, "drafts")
    }

    pub fn get_draft(&self, id: &str) -> GoogleResult<GmailApiDraft> {
        self.request("GET", &format!("/drafts/{id}?format=full"), None)
    }

    /// Create a draft from raw base64url MIME; returns the draft id.
    pub fn create_draft(&self, raw: &str, thread_id: Option<&str>) -> GoogleResult<String> {
        let r: GmailIdResponse = self.request("POST", "/drafts", Some(draft_body(raw, thread_id)))?;
        Ok(r.id)
    }

    pub fn update_draft(&self, id: &str, raw: &str, thread_id: Option<&str>) -> GoogleResult<String> {
        let r: GmailIdResponse = self.request("PUT", &format!("/drafts/{id}"), Some(draft_body(raw, thread_id)))?;
        Ok(r.id)
    }

    pub fn delete_draft(&self, id: &str) -> GoogleResult<()> {
        self.request_unit("DELETE", &format!("/drafts/{id}"), None)
    }

    pub fn get_thread_metadata(&self, id: &str) -> GoogleResult<GmailApiThread> {
        let headers = ["Subject", "From", "To", "Date"]
            .iter()
            .map(|h| format!("metadataHeaders={h}"))
            .collect::<Vec<_>>()
            .join("&");
        self.request("GET", &format!("/threads/{id}?format=metadata&{headers}"), None)
    }

    pub fn get_thread_full(&self, id: &str) -> GoogleResult<GmailApiThread> {
        self.request("GET", &format!("/threads/{id}?format=full"), None)
    }

    pub fn modify_thread(&self, id: &str, add_label_ids: &[String], remove_label_ids: &[String]) -> GoogleResult<()> {
        self.request_unit(
            "POST",
            &format!("/threads/{id}/modify"),
            Some(json!({ "addLabelIds": add_label_ids, "removeLabelIds": remove_label_ids })),
        )
    }

    pub fn modify_message(&self, id: &str, add_label_ids: &[String], remove_label_ids: &[String]) -> GoogleResult<()> {
        self.request_unit(
            "POST",
            &format!("/messages/{id}/modify"),
            Some(json!({ "addLabelIds": add_label_ids, "removeLabelIds": remove_label_ids })),
        )
    }

    /// The value of a message's RFC-822 Message-ID header (with angle brackets), if any.
    pub fn get_rfc822_message_id(&self, id: &str) -> GoogleResult<Option<String>> {
        let r: Value = self.request("GET", &format!("/messages/{id}?format=metadata&metadataHeaders=Message-ID"), None)?;
        Ok(r.pointer("/payload/headers")
            .and_then(Value::as_array)
            .and_then(|hs| {
                hs.iter().find(|h| {
                    h.get("name").and_then(Value::as_str).is_some_and(|n| n.eq_ignore_ascii_case("message-id"))
                })
            })
            .and_then(|h| h.get("value").and_then(Value::as_str))
            .map(str::to_owned))
    }

    /// Find a message in THIS account by its RFC-822 Message-ID (matches a copy
    /// imported from another account).
    pub fn find_message_id_by_rfc822(&self, rfc822_message_id: &str) -> GoogleResult<Option<String>> {
        let bare = rfc822_message_id.strip_prefix('<').unwrap_or(rfc822_message_id);
        let bare = bare.strip_suffix('>').unwrap_or(bare);
        let q = format!("rfc822msgid:{bare}");
        let r: Value = self.request("GET", &format!("/messages?{}", query([("q", q.as_str()), ("maxResults", "1")])), None)?;
        Ok(r.pointer("/messages/0/id").and_then(Value::as_str).map(str::to_owned))
    }

    pub fn trash_thread(&self, id: &str) -> GoogleResult<()> {
        self.request_unit("POST", &format!("/threads/{id}/trash"), None)
    }

    // Undo of trash_thread. Gmail has a dedicated endpoint for this: removing the
    // TRASH label via modify is not equivalent, and the local rows were deleted
    // when the thread was trashed, so the caller re-fetches the thread afterwards.
    pub fn untrash_thread(&self, id: &str) -> GoogleResult<()> {
        self.request_unit("POST", &format!("/threads/{id}/untrash"), None)
    }

    /// Send raw base64url MIME; returns the sent message id.
    pub fn send_message(&self, raw: &str, thread_id: Option<&str>) -> GoogleResult<String> {
        let body = match thread_id.filter(|t| !t.is_empty()) {
            Some(t) => json!({ "raw": raw, "threadId": t }),
            None => json!({ "raw": raw }),
        };
        let r: GmailIdResponse = self.request("POST", "/messages/send", Some(body))?;
        Ok(r.id)
    }

    /// `threadsUnread` of the INBOX label.
    pub fn get_inbox_unread(&self) -> GoogleResult<u32> {
        let r: Value = self.request("GET", "/labels/INBOX", None)?;
        Ok(r.get("threadsUnread").and_then(Value::as_u64).unwrap_or(0) as u32)
    }

    pub fn watch(&self, topic_name: &str, label_ids: &[String]) -> GoogleResult<GmailWatchResponse> {
        self.request("POST", "/watch", Some(json!({ "topicName": topic_name, "labelIds": label_ids })))
    }

    pub fn stop_watch(&self) -> GoogleResult<()> {
        self.request_unit("POST", "/stop", None)
    }
}

/// The address of the signed-in user, verified straight from Google with a
/// freshly minted access token (used by add-account and reconnect).
pub fn fetch_profile_email(access_token: &str) -> GoogleResult<String> {
    let client = GmailClient::new(Arc::new(StaticToken(access_token.to_owned())));
    client.get_profile().map(|p| p.email_address)
}

fn draft_body(raw: &str, thread_id: Option<&str>) -> Value {
    match thread_id.filter(|t| !t.is_empty()) {
        Some(t) => json!({ "message": { "raw": raw, "threadId": t } }),
        None => json!({ "message": { "raw": raw } }),
    }
}

fn to_json(v: &impl serde::Serialize) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

/// `r[key]` as a list, `[]` when the key is absent (Gmail omits empty arrays).
fn field<T: DeserializeOwned>(r: &Value, key: &str) -> GoogleResult<Vec<T>> {
    match r.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(v) => serde_json::from_value(v.clone())
            .map_err(|e| GoogleError::other(format!("Gmail API: unexpected `{key}` shape: {e}"))),
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::testutil::{Reply, ScriptedTokens, StubServer};

    const BASE_PATH: &str = "/gmail/v1/users/me";

    fn client(server: &StubServer, tokens: &[&str]) -> GmailClient {
        GmailClient::new(ScriptedTokens::new(tokens))
            .with_base_url(format!("{}{BASE_PATH}", server.url))
            .with_sleep(|_| {})
    }

    fn ok(v: Value) -> Reply {
        Reply::json(200, v)
    }

    #[test]
    fn default_base_url_is_the_gmail_api() {
        assert_eq!(GMAIL_BASE_URL, "https://gmail.googleapis.com/gmail/v1/users/me");
    }

    #[test]
    fn requests_carry_the_bearer_token_and_hit_the_right_path() {
        let server = StubServer::script(vec![ok(json!({"emailAddress": "a@example.com"}))]);
        let p = client(&server, &["at-1"]).get_profile().unwrap();
        assert_eq!(p.email_address, "a@example.com");
        let req = &server.requests()[0];
        assert_eq!(req.target, "/gmail/v1/users/me/profile");
        assert_eq!(req.header("authorization"), Some("Bearer at-1"));
    }

    #[test]
    fn list_inbox_threads_is_empty_when_gmail_omits_the_key() {
        let server = StubServer::script(vec![ok(json!({"resultSizeEstimate": 0}))]);
        assert!(client(&server, &["at"]).list_inbox_threads(25).unwrap().is_empty());
        assert!(server.requests()[0].target.contains("/threads?labelIds=INBOX&maxResults=25"));
    }

    #[test]
    fn a_401_forces_one_token_refresh_and_a_retry() {
        let server = StubServer::script(vec![Reply::status(401), ok(json!({"id": "t1"}))]);
        client(&server, &["stale", "fresh"]).get_thread_full("t1").unwrap();
        let reqs = server.requests();
        assert_eq!(reqs.len(), 2);
        assert_eq!(reqs[0].header("authorization"), Some("Bearer stale"));
        assert_eq!(reqs[1].header("authorization"), Some("Bearer fresh"));
    }

    #[test]
    fn a_second_401_is_an_error() {
        let server = StubServer::script(vec![Reply::status(401)]);
        let e = client(&server, &["a", "b"]).get_thread_full("t1").unwrap_err();
        assert_eq!(e.status, Some(401));
        assert_eq!(server.count(), 2);
    }

    #[test]
    fn a_429_retries_with_exponential_backoff_then_succeeds() {
        let server = StubServer::script(vec![Reply::status(429), Reply::status(429), ok(json!({"id": "t1"}))]);
        let sleeps = Arc::new(parking_lot::Mutex::new(Vec::new()));
        let s = sleeps.clone();
        let c = client(&server, &["at"]).with_sleep(move |d| s.lock().push(d));
        c.get_thread_full("t1").unwrap();
        assert_eq!(server.count(), 3);
        assert_eq!(*sleeps.lock(), vec![Duration::from_millis(500), Duration::from_millis(1000)]);
    }

    #[test]
    fn a_persistent_500_eventually_fails_with_the_status() {
        let server = StubServer::script(vec![Reply::status(500)]);
        let e = client(&server, &["at"]).get_thread_full("t1").unwrap_err();
        assert!(e.message.contains("500"), "{}", e.message);
        assert_eq!(e.status, Some(500));
        assert!(e.is_transient());
        assert_eq!(server.count(), 4);
    }

    #[test]
    fn modify_thread_and_send_message_post_the_right_json() {
        let server = StubServer::script(vec![Reply::status(200), ok(json!({"id": "m-new"}))]);
        let c = client(&server, &["at"]);
        c.modify_thread("t1", &["UNREAD".into()], &["INBOX".into()]).unwrap();
        assert_eq!(c.send_message("RAW64", Some("t1")).unwrap(), "m-new");
        let reqs = server.requests();
        assert!(reqs[0].target.contains("/threads/t1/modify"));
        assert_eq!(reqs[0].json(), json!({"addLabelIds": ["UNREAD"], "removeLabelIds": ["INBOX"]}));
        assert_eq!(reqs[0].header("content-type"), Some("application/json"));
        assert!(reqs[1].target.contains("/messages/send"));
        assert_eq!(reqs[1].json(), json!({"raw": "RAW64", "threadId": "t1"}));
    }

    #[test]
    fn send_message_without_thread_omits_thread_id() {
        let server = StubServer::script(vec![ok(json!({"id": "m"}))]);
        client(&server, &["at"]).send_message("RAW", None).unwrap();
        assert_eq!(server.requests()[0].json(), json!({"raw": "RAW"}));
    }

    #[test]
    fn get_thread_metadata_asks_for_the_display_headers() {
        let server = StubServer::script(vec![ok(json!({"id": "t1"}))]);
        client(&server, &["at"]).get_thread_metadata("t1").unwrap();
        let target = &server.requests()[0].target;
        assert!(target.contains("format=metadata"));
        for h in ["Subject", "From", "To", "Date"] {
            assert!(target.contains(&format!("metadataHeaders={h}")), "{h}");
        }
    }

    #[test]
    fn list_history_passes_start_history_id_and_page_token() {
        let server = StubServer::script(vec![ok(json!({"history": [], "historyId": "99"}))]);
        let r = client(&server, &["at"]).list_history("42", Some("PT")).unwrap();
        assert_eq!(r.history_id, "99");
        assert!(server.requests()[0].target.contains("/history?startHistoryId=42&pageToken=PT"));
    }

    #[test]
    fn list_thread_stubs_builds_label_q_and_page_params() {
        let server = StubServer::script(vec![ok(json!({"threads": [{"id": "t1"}], "nextPageToken": "N"}))]);
        let r = client(&server, &["at"])
            .list_thread_stubs(&ThreadListOptions {
                label_ids: vec!["SPAM".into()],
                q: Some("newer_than:90d".into()),
                max_results: Some(25),
                page_token: Some("P".into()),
            })
            .unwrap();
        let req = &server.requests()[0];
        assert!(req.target.contains("labelIds=SPAM"));
        assert!(req.target.contains("q=newer_than%3A90d"));
        assert_eq!(req.param("maxResults").as_deref(), Some("25"));
        assert_eq!(req.param("pageToken").as_deref(), Some("P"));
        assert_eq!(r.threads.len(), 1);
        assert_eq!(r.next_page_token.as_deref(), Some("N"));
    }

    #[test]
    fn list_message_stubs_sends_label_and_max_results() {
        let server = StubServer::script(vec![ok(json!({"messages": [{"id": "m1", "threadId": "t1"}], "nextPageToken": "PAGE2"}))]);
        let r = client(&server, &["at"])
            .list_message_stubs(&MessageListOptions {
                label_ids: vec!["Label_7".into()],
                max_results: Some(500),
                page_token: None,
            })
            .unwrap();
        assert_eq!(r.messages, vec![GmailMessageStub { id: "m1".into(), thread_id: "t1".into() }]);
        assert_eq!(r.next_page_token.as_deref(), Some("PAGE2"));
        let target = &server.requests()[0].target;
        assert!(target.contains("/messages?"));
        assert!(target.contains("labelIds=Label_7"));
        assert!(target.contains("maxResults=500"));
    }

    #[test]
    fn list_message_stubs_defaults_to_empty_when_gmail_omits_messages() {
        let server = StubServer::script(vec![ok(json!({}))]);
        let r = client(&server, &["at"])
            .list_message_stubs(&MessageListOptions { label_ids: vec!["L".into()], ..Default::default() })
            .unwrap();
        assert!(r.messages.is_empty());
        assert_eq!(r.next_page_token, None);
        assert_eq!(server.requests()[0].param("maxResults").as_deref(), Some("500"));
    }

    #[test]
    fn insert_message_posts_raw_with_received_time_source_and_labels() {
        let server = StubServer::script(vec![ok(json!({"id": "new"}))]);
        let id = client(&server, &["at"]).insert_message("RAW64", &["INBOX".into(), "UNREAD".into()]).unwrap();
        assert_eq!(id, "new");
        let req = &server.requests()[0];
        assert!(req.target.contains("/messages?internalDateSource=receivedTime"));
        assert_eq!(req.json(), json!({"raw": "RAW64", "labelIds": ["INBOX", "UNREAD"]}));
    }

    #[test]
    fn errors_carry_the_http_status() {
        let server = StubServer::script(vec![Reply::status(404)]);
        let e = client(&server, &["at"]).list_history("42", None).unwrap_err();
        assert_eq!(e.status, Some(404));
        assert_eq!(e.kind, crate::error::ErrorKind::Api);
    }

    #[test]
    fn insufficient_scope_errors_are_classified() {
        let body = json!({"error": {"code": 403, "errors": [{"reason": "insufficientPermissions"}]}});
        let server = StubServer::script(vec![Reply::json(403, body)]);
        let e = client(&server, &["at"]).get_profile().unwrap_err();
        assert!(e.is_scope_insufficient());
    }

    #[test]
    fn watch_posts_topic_and_inbox_label_filter() {
        let server = StubServer::script(vec![ok(json!({"historyId": "99", "expiration": "1700000000000"}))]);
        let r = client(&server, &["at"]).watch("projects/p/topics/t", &["INBOX".into()]).unwrap();
        assert_eq!(r, GmailWatchResponse { history_id: "99".into(), expiration: "1700000000000".into() });
        let req = &server.requests()[0];
        assert_eq!(req.target, "/gmail/v1/users/me/watch");
        assert_eq!(req.method, "POST");
        assert_eq!(req.json(), json!({"topicName": "projects/p/topics/t", "labelIds": ["INBOX"]}));
    }

    #[test]
    fn stop_watch_posts_to_the_stop_endpoint() {
        let server = StubServer::script(vec![ok(json!({}))]);
        client(&server, &["at"]).stop_watch().unwrap();
        let req = &server.requests()[0];
        assert_eq!(req.target, "/gmail/v1/users/me/stop");
        assert_eq!(req.method, "POST");
    }

    #[test]
    fn bodyless_posts_and_empty_responses_work() {
        let server = StubServer::script(vec![Reply::status(200)]);
        let c = client(&server, &["at"]);
        c.trash_thread("t1").unwrap();
        c.untrash_thread("t1").unwrap();
        c.delete_label("L1").unwrap();
        let reqs = server.requests();
        assert_eq!(
            reqs.iter().map(|r| (r.method.as_str(), r.target.as_str())).collect::<Vec<_>>(),
            vec![
                ("POST", "/gmail/v1/users/me/threads/t1/trash"),
                ("POST", "/gmail/v1/users/me/threads/t1/untrash"),
                ("DELETE", "/gmail/v1/users/me/labels/L1"),
            ]
        );
    }

    #[test]
    fn draft_calls_wrap_raw_in_a_message() {
        let server = StubServer::script(vec![ok(json!({"id": "d1"})), ok(json!({"id": "d1"}))]);
        let c = client(&server, &["at"]);
        assert_eq!(c.create_draft("RAW", Some("t9")).unwrap(), "d1");
        assert_eq!(c.update_draft("d1", "RAW2", None).unwrap(), "d1");
        let reqs = server.requests();
        assert_eq!(reqs[0].json(), json!({"message": {"raw": "RAW", "threadId": "t9"}}));
        assert_eq!(reqs[1].method, "PUT");
        assert_eq!(reqs[1].json(), json!({"message": {"raw": "RAW2"}}));
    }

    #[test]
    fn rfc822_lookup_helpers() {
        let server = StubServer::script(vec![
            ok(json!({"payload": {"headers": [{"name": "message-id", "value": "<x@y>"}]}})),
            ok(json!({"messages": [{"id": "found"}]})),
            ok(json!({})),
        ]);
        let c = client(&server, &["at"]);
        assert_eq!(c.get_rfc822_message_id("m1").unwrap().as_deref(), Some("<x@y>"));
        assert_eq!(c.find_message_id_by_rfc822("<x@y>").unwrap().as_deref(), Some("found"));
        assert_eq!(c.find_message_id_by_rfc822("z@y").unwrap(), None);
        assert_eq!(server.requests()[1].param("q").as_deref(), Some("rfc822msgid:x@y"));
        assert_eq!(server.requests()[1].param("maxResults").as_deref(), Some("1"));
    }

    #[test]
    fn attachment_bytes_are_decoded() {
        let server = StubServer::script(vec![ok(json!({"data": "aGk_"}))]);
        assert_eq!(client(&server, &["at"]).get_attachment_bytes("m", "a").unwrap(), vec![b'h', b'i', 0x3f]);
    }

    #[test]
    fn network_failure_is_a_transport_error() {
        // Nothing listens on port 1.
        let c = GmailClient::new(ScriptedTokens::new(&["at"])).with_base_url("http://127.0.0.1:1").with_sleep(|_| {});
        let e = c.get_profile().unwrap_err();
        assert!(e.is_transient());
        assert_eq!(e.status, None);
    }

    #[test]
    fn label_crud_round_trips_typed_shapes() {
        let label = json!({"id": "Label_1", "name": "Work", "type": "user",
            "color": {"backgroundColor": "#000000", "textColor": "#ffffff"},
            "labelListVisibility": "labelShow", "messageListVisibility": "show"});
        let server = StubServer::script(vec![ok(json!({"labels": [label.clone()]})), ok(label.clone()), ok(label)]);
        let c = client(&server, &["at"]);
        let labels = c.list_labels().unwrap();
        assert_eq!(labels[0].name, "Work");
        c.create_label(&GmailLabelBody { name: "Work".into(), color: None }).unwrap();
        c.update_label(
            "Label_1",
            &GmailLabelPatch { name: Some("W".into()), label_list_visibility: Some(gn_core::LabelListVisibility::Hide), ..Default::default() },
        )
        .unwrap();
        let reqs = server.requests();
        assert_eq!(reqs[1].json(), json!({"name": "Work"}));
        assert_eq!(reqs[2].method, "PATCH");
        assert_eq!(reqs[2].json(), json!({"name": "W", "labelListVisibility": "labelHide"}));
    }

    #[test]
    fn inbox_unread_counter() {
        let server = StubServer::script(vec![ok(json!({"threadsUnread": 7}))]);
        assert_eq!(client(&server, &["at"]).get_inbox_unread().unwrap(), 7);
    }

    #[test]
    fn client_is_shareable_across_worker_threads() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<GmailClient>();
    }
}
