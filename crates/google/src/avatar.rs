//! Fetches a directory contact's Google-hosted avatar photo (with the
//! account's bearer token) and returns its bytes plus content type as a
//! `gn_core::AvatarImage`, without ever hotlinking a Google URL from the UI.
//! Only allows https googleusercontent.com hosts and enforces a 3s timeout.

use std::time::Duration;

use gn_core::AvatarImage;

use crate::http::Http;

const ALLOWED_HOST_SUFFIX: &str = "googleusercontent.com";
const TIMEOUT: Duration = Duration::from_secs(3);

// Security guard: only fetch https:// URLs whose PARSED hostname is exactly
// googleusercontent.com or a subdomain of it. This checks the parsed host,
// never the raw string, so it can't be fooled by substring/lookalike tricks
// (`googleusercontent.com.evil.com`, `evilgoogleusercontent.com`) or
// userinfo/query tricks that merely contain the allowed host somewhere in the
// URL text (`https://googleusercontent.com@evil.com/`, `https://evil.com/?u=...`).
pub fn is_allowed_avatar_url(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else { return false };
    if parsed.scheme() != "https" {
        return false;
    }
    let Some(host) = parsed.host_str() else { return false };
    let host = host.to_lowercase();
    host == ALLOWED_HOST_SUFFIX || host.ends_with(&format!(".{ALLOWED_HOST_SUFFIX}"))
}

// Fetches the photo with the account's bearer token, 3s hard cap, and returns
// the image: or None on ANY failure (disallowed host, timeout, non-2xx,
// network error), silently. Callers never need to distinguish why; composing
// must keep working with the initials fallback either way.
pub fn fetch_avatar(token: &str, url: &str) -> Option<AvatarImage> {
    if !is_allowed_avatar_url(url) {
        return None;
    }
    fetch_unchecked(&Http::new(TIMEOUT), token, url)
}

/// The fetch without the host allow-list (the guard lives in `fetch_avatar`;
/// split out so tests can point at a local server).
fn fetch_unchecked(http: &Http, token: &str, url: &str) -> Option<AvatarImage> {
    let res = http.get(url, Some(token)).ok()?;
    if !res.ok() {
        return None;
    }
    let mime_type = res.content_type.filter(|c| !c.is_empty()).unwrap_or_else(|| "image/jpeg".to_owned());
    Some(AvatarImage { mime_type, bytes: res.body })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Reply, StubServer};

    #[test]
    fn accepts_https_googleusercontent_hosts_and_the_apex() {
        assert!(is_allowed_avatar_url("https://lh3.googleusercontent.com/a/photo"));
        assert!(is_allowed_avatar_url("https://googleusercontent.com/a/photo"));
        assert!(is_allowed_avatar_url("https://LH3.GoogleUserContent.com/a/photo"));
    }

    #[test]
    fn rejects_lookalikes_and_tricks() {
        for url in [
            "http://lh3.googleusercontent.com/a/photo",
            "https://googleusercontent.com.evil.com/a/photo",
            "https://evilgoogleusercontent.com/a/photo",
            "https://googleusercontent.com@evil.com/a/photo",
            "https://evil.com/?u=googleusercontent.com",
            "not a url",
            "javascript:alert(1)",
        ] {
            assert!(!is_allowed_avatar_url(url), "{url}");
        }
    }

    #[test]
    fn fetches_with_the_bearer_token_and_returns_bytes_and_content_type() {
        let server = StubServer::script(vec![Reply::bytes(200, "image/png", &[1, 2, 3, 4])]);
        let img = fetch_unchecked(&Http::new(TIMEOUT), "tok-123", &format!("{}/a/photo", server.url)).unwrap();
        assert_eq!(img, AvatarImage { mime_type: "image/png".into(), bytes: vec![1, 2, 3, 4] });
        assert_eq!(server.requests()[0].header("authorization"), Some("Bearer tok-123"));
    }

    #[test]
    fn a_disallowed_host_is_rejected_without_ever_fetching() {
        let server = StubServer::script(vec![Reply::bytes(200, "image/png", &[1])]);
        // Plain http to a local server fails the allow-list before any request is made.
        assert!(fetch_avatar("tok", &format!("{}/a/photo", server.url)).is_none());
        assert!(fetch_avatar("tok", "https://evil.com/a/photo").is_none());
        assert_eq!(server.count(), 0);
    }

    #[test]
    fn a_non_2xx_response_is_none() {
        let server = StubServer::script(vec![Reply::status(404)]);
        assert!(fetch_unchecked(&Http::new(TIMEOUT), "tok", &format!("{}/a/missing", server.url)).is_none());
    }

    #[test]
    fn a_network_error_is_none() {
        assert!(fetch_unchecked(&Http::new(TIMEOUT), "tok", "http://127.0.0.1:1/a/photo").is_none());
    }

    #[test]
    fn a_hung_server_times_out_to_none() {
        let server = StubServer::start(|_, _| {
            std::thread::sleep(Duration::from_millis(600));
            Reply::bytes(200, "image/png", &[1])
        });
        let http = Http::new(Duration::from_millis(150));
        assert!(fetch_unchecked(&http, "tok", &format!("{}/a/photo", server.url)).is_none());
    }

    #[test]
    fn a_missing_content_type_defaults_to_jpeg() {
        let server = StubServer::script(vec![Reply::bytes(200, "", &[9])]);
        let img = fetch_unchecked(&Http::new(TIMEOUT), "tok", &format!("{}/a/photo", server.url)).unwrap();
        assert_eq!(img, AvatarImage { mime_type: "image/jpeg".into(), bytes: vec![9] });
    }
}
