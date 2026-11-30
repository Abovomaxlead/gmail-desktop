//! Thin blocking HTTP layer over `ureq` shared by every Google client: one
//! agent per client with its own global timeout, non-2xx statuses returned as
//! data (not errors), response bodies read fully, and ureq's transport errors
//! folded into `GoogleError`. Also holds the URL building helpers.

use std::time::Duration;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use ureq::http;

use crate::error::{GoogleError, GoogleResult};

/// Largest response body read into memory (Gmail attachments top out at 25 MB
/// before base64 inflation).
const MAX_BODY_BYTES: u64 = 128 * 1024 * 1024;

/// JavaScript's `encodeURIComponent` keeps `A-Z a-z 0-9 - _ . ! ~ * ' ( )`.
const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

/// Percent-encode one URL path segment the way `encodeURIComponent` does.
pub(crate) fn encode_component(s: &str) -> String {
    utf8_percent_encode(s, COMPONENT).to_string()
}

/// `application/x-www-form-urlencoded` / URLSearchParams serialisation.
pub(crate) fn query<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let mut ser = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        ser.append_pair(k, v);
    }
    ser.finish()
}

#[derive(Debug)]
pub(crate) struct Response {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

#[derive(Clone)]
pub(crate) struct Http {
    agent: ureq::Agent,
}

impl Http {
    pub fn new(timeout: Duration) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(timeout))
            .build()
            .into();
        Self { agent }
    }

    /// Send one request. `body` is `(content-type, bytes)`. Any HTTP answer, even
    /// 4xx/5xx, is `Ok`; only failing to get an answer is an error.
    pub fn send(
        &self,
        method: &str,
        url: &str,
        bearer: Option<&str>,
        body: Option<(&str, Vec<u8>)>,
    ) -> GoogleResult<Response> {
        let mut builder = http::Request::builder().method(method).uri(url);
        if let Some(token) = bearer {
            builder = builder.header("Authorization", format!("Bearer {token}"));
        }
        let has_payload = !matches!(method, "GET" | "HEAD" | "DELETE") || body.is_some();
        let result = if has_payload {
            let (content_type, bytes) = match body {
                Some((ct, bytes)) => (Some(ct), bytes),
                None => (None, Vec::new()),
            };
            if let Some(ct) = content_type {
                builder = builder.header("Content-Type", ct);
            }
            let req = builder.body(bytes).map_err(|e| GoogleError::other(format!("bad request: {e}")))?;
            self.agent.run(req)
        } else {
            let req = builder.body(()).map_err(|e| GoogleError::other(format!("bad request: {e}")))?;
            self.agent.run(req)
        };
        let mut resp = result.map_err(map_transport)?;
        let status = resp.status().as_u16();
        let content_type = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let body = resp
            .body_mut()
            .with_config()
            .limit(MAX_BODY_BYTES)
            .read_to_vec()
            .map_err(map_transport)?;
        Ok(Response { status, content_type, body })
    }

    pub fn get(&self, url: &str, bearer: Option<&str>) -> GoogleResult<Response> {
        self.send("GET", url, bearer, None)
    }
}

fn map_transport(e: ureq::Error) -> GoogleError {
    match e {
        ureq::Error::BadUri(_) | ureq::Error::Http(_) | ureq::Error::InvalidProxyUrl => {
            GoogleError::other(format!("invalid request: {e}"))
        }
        other => GoogleError::network(format!("network error: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_encoding_matches_encode_uri_component() {
        assert_eq!(encode_component("me@x.com"), "me%40x.com");
        assert_eq!(encode_component("a b/c"), "a%20b%2Fc");
        assert_eq!(encode_component("FILTER_1-x.~!*'()"), "FILTER_1-x.~!*'()");
    }

    #[test]
    fn query_uses_form_encoding() {
        assert_eq!(query([("q", "newer_than:90d"), ("n", "a b")]), "q=newer_than%3A90d&n=a+b");
    }
}
