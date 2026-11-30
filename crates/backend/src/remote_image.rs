//! `fetch_remote_image`: downloads a mail-body `<img>` for the native HTML
//! renderer (the UI never touches the network itself). Plain GET with no
//! credentials, a size cap, a timeout and a content-type check; refuses
//! non-http(s) schemes and literal loopback/private/link-local hosts (on every
//! redirect hop too) so a message cannot make the app probe the local machine or
//! network. Hostnames that merely *resolve* to a private address are not caught:
//! there is no resolver hook in the HTTP client.

use std::net::IpAddr;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use gn_core::types::AvatarImage;

/// Largest image body accepted.
pub const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_REDIRECTS: u32 = 5;

pub fn fetch_remote_image(url: &str) -> Result<AvatarImage> {
    fetch_with(url, MAX_IMAGE_BYTES, TIMEOUT, &|u| u.host().is_none_or(|h| is_local_host(&h)))
}

/// Redirects are followed by hand (at most [`MAX_REDIRECTS`]) so every hop passes the same
/// scheme and host checks as the first request: a public URL must not be able to bounce
/// the app to `http://127.0.0.1/...`.
fn fetch_with(url: &str, max_bytes: u64, timeout: Duration, is_blocked: &dyn Fn(&url::Url) -> bool) -> Result<AvatarImage> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .build()
        .into();
    let mut current = url::Url::parse(url).with_context(|| format!("not a valid image URL: {url}"))?;
    for _ in 0..=MAX_REDIRECTS {
        if !matches!(current.scheme(), "http" | "https") {
            bail!("refusing to fetch a {} image", current.scheme());
        }
        if is_blocked(&current) {
            bail!("refusing to fetch an image from a local address");
        }
        let mut response = agent
            .get(current.as_str())
            .header("Accept", "image/*")
            .call()
            .with_context(|| format!("image request failed: {current}"))?;
        let status = response.status().as_u16();
        if (300..400).contains(&status) {
            let location = response
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .with_context(|| format!("redirect ({status}) without a Location"))?;
            current = current.join(location).with_context(|| format!("bad redirect target {location:?}"))?;
            continue;
        }
        if !(200..300).contains(&status) {
            bail!("image request failed: HTTP {status}");
        }
        let mime_type = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .map(|ct| ct.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
            .unwrap_or_default();
        if !mime_type.starts_with("image/") {
            bail!("not an image (content-type {:?})", if mime_type.is_empty() { "missing" } else { &mime_type });
        }
        if response.body().content_length().is_some_and(|len| len > max_bytes) {
            bail!("image is larger than {max_bytes} bytes");
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(max_bytes)
            .read_to_vec()
            .with_context(|| format!("image is larger than {max_bytes} bytes or the download failed"))?;
        return Ok(AvatarImage { mime_type, bytes });
    }
    bail!("too many redirects")
}

fn is_local_host(host: &url::Host<&str>) -> bool {
    match host {
        url::Host::Domain(d) => {
            let d = d.trim_end_matches('.').to_ascii_lowercase();
            d == "localhost" || d.ends_with(".localhost")
        }
        url::Host::Ipv4(ip) => is_local_ip(IpAddr::V4(*ip)),
        url::Host::Ipv6(ip) => is_local_ip(IpAddr::V6(*ip)),
    }
}

fn is_local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback() || v4.is_private() || v4.is_link_local() || v4.is_unspecified() || v4.is_broadcast()
        }
        IpAddr::V6(v6) => {
            // unique-local fc00::/7 and link-local fe80::/10 are not exposed as stable helpers.
            let first = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
                || v6.to_ipv4_mapped().is_some_and(|v4| is_local_ip(IpAddr::V4(v4)))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    use super::*;

    /// Serves one canned HTTP response and returns the server URL.
    fn serve(status: &str, content_type: Option<&str>, body: &[u8]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/pic", listener.local_addr().unwrap());
        let head = format!(
            "HTTP/1.1 {status}\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n",
            content_type.map_or(String::new(), |ct| format!("Content-Type: {ct}\r\n")),
            body.len()
        );
        let body = body.to_vec();
        std::thread::spawn(move || {
            if let Ok((mut conn, _)) = listener.accept() {
                let mut reader = BufReader::new(conn.try_clone().unwrap());
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 && line.trim() != "" {
                    line.clear();
                }
                let _ = conn.write_all(head.as_bytes());
                let _ = conn.write_all(&body);
            }
        });
        url
    }

    fn fetch_local(url: &str, max: u64) -> Result<AvatarImage> {
        fetch_with(url, max, Duration::from_secs(5), &|_| false)
    }

    #[test]
    fn returns_the_bytes_and_the_bare_content_type() {
        let url = serve("200 OK", Some("Image/PNG; charset=binary"), b"\x89PNGdata");
        let img = fetch_local(&url, 1024).unwrap();
        assert_eq!(img.mime_type, "image/png");
        assert_eq!(img.bytes, b"\x89PNGdata");
    }

    #[test]
    fn rejects_non_image_content() {
        let url = serve("200 OK", Some("text/html"), b"<html>");
        assert!(fetch_local(&url, 1024).unwrap_err().to_string().contains("not an image"));
        let url = serve("200 OK", None, b"??");
        assert!(fetch_local(&url, 1024).unwrap_err().to_string().contains("missing"));
    }

    #[test]
    fn rejects_an_image_over_the_size_cap() {
        let url = serve("200 OK", Some("image/jpeg"), &[0u8; 4096]);
        assert!(fetch_local(&url, 1024).unwrap_err().to_string().contains("larger than"));
    }

    #[test]
    fn a_404_is_an_error() {
        let url = serve("404 Not Found", Some("image/png"), b"nope");
        assert!(fetch_local(&url, 1024).is_err());
    }

    /// Serves one 302 pointing at `location`; repeats forever so a loop can be tested.
    fn serve_redirect(location: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/r", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten().take(8) {
                let mut conn = conn;
                let mut reader = BufReader::new(conn.try_clone().unwrap());
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 && !line.trim().is_empty() {
                    line.clear();
                }
                let head = format!("HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                let _ = conn.write_all(head.as_bytes());
            }
        });
        url
    }

    #[test]
    fn follows_a_redirect_to_the_real_image() {
        let target = serve("200 OK", Some("image/gif"), b"GIF89a");
        let img = fetch_local(&serve_redirect(target), 1024).unwrap();
        assert_eq!((img.mime_type.as_str(), img.bytes.as_slice()), ("image/gif", b"GIF89a".as_slice()));
    }

    #[test]
    fn a_redirect_hop_is_checked_like_the_first_request() {
        let secret = serve("200 OK", Some("image/png"), b"secret");
        let blocked_port = url::Url::parse(&secret).unwrap().port();
        let start = serve_redirect(secret);
        let err = fetch_with(&start, 1024, Duration::from_secs(5), &|u| u.port() == blocked_port).unwrap_err();
        assert!(err.to_string().contains("local address"), "{err}");
        // A redirect into another scheme is refused too.
        let err = fetch_local(&serve_redirect("file:///etc/passwd".into()), 1024).unwrap_err();
        assert!(err.to_string().contains("refusing"), "{err}");
    }

    #[test]
    fn a_redirect_loop_gives_up() {
        // A relative redirect to itself never terminates.
        let looping = serve_redirect("/r".into());
        assert!(fetch_local(&looping, 1024).unwrap_err().to_string().contains("too many redirects"));
    }

    #[test]
    fn refuses_other_schemes_and_local_hosts() {
        for url in [
            "file:///etc/passwd",
            "ftp://example.com/a.png",
            "http://127.0.0.1:8080/a.png",
            "http://localhost/a.png",
            "http://192.168.1.10/a.png",
            "http://10.0.0.1/a.png",
            "http://169.254.169.254/latest",
            "http://[::1]/a.png",
            "http://[fd00::1]/a.png",
            "http://[::ffff:127.0.0.1]/a.png",
            "not a url",
        ] {
            assert!(fetch_remote_image(url).is_err(), "{url} must be refused");
        }
    }
}
