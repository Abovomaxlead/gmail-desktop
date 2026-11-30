//! Builds the compose seed for "Forward": prefixes the subject with "Fwd:"
//! (unless already present) and prepends a quoted "---------- Forwarded
//! message ----------" header block (From/Date/Subject/To) before the original
//! message body, HTML-escaping the header values.

use chrono::DateTime;

use crate::types::{ComposeSeed, MessageRow};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `Date.prototype.toUTCString` format: `Wed, 01 Jul 2026 00:00:00 GMT`.
fn utc_string(epoch_ms: i64) -> String {
    match DateTime::from_timestamp_millis(epoch_ms) {
        Some(d) => d.format("%a, %d %b %Y %H:%M:%S GMT").to_string(),
        None => "Invalid Date".to_string(),
    }
}

pub fn forward_seed(msg: &MessageRow) -> ComposeSeed {
    let body = match &msg.body_html {
        Some(html) => html.clone(),
        None => format!("<div>{}</div>", esc(msg.body_text.as_deref().unwrap_or("")).replace('\n', "<br>")),
    };
    let has_prefix = msg.subject.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("fwd:"));
    ComposeSeed {
        subject: Some(if has_prefix { msg.subject.clone() } else { format!("Fwd: {}", msg.subject) }),
        html: Some(
            [
                "<br><br>---------- Forwarded message ----------<br>".to_string(),
                format!("From: {}<br>", esc(&msg.from)),
                format!("Date: {}<br>", utc_string(msg.date)),
                format!("Subject: {}<br>", esc(&msg.subject)),
                format!("To: {}<br><br>", esc(&msg.to)),
                body,
            ]
            .concat(),
        ),
        ..ComposeSeed::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg() -> MessageRow {
        MessageRow {
            id: "m1".into(),
            thread_id: "t1".into(),
            from: "Bob <bob@y.com>".into(),
            to: "me@x.com".into(),
            cc: String::new(),
            subject: "Numbers".into(),
            date: 1_782_864_000_000, // 2026-07-01T00:00:00Z
            header_date: None,
            message_id_header: "<x@y>".into(),
            references_header: String::new(),
            body_html: Some("<p>hi</p>".into()),
            body_text: Some("hi".into()),
            attachments: vec![],
            label_ids: vec!["INBOX".into()],
        }
    }

    #[test]
    fn prefixes_fwd_quotes_the_original_and_starts_a_new_thread() {
        let seed = forward_seed(&msg());
        assert_eq!(seed.subject.as_deref(), Some("Fwd: Numbers"));
        assert!(seed.thread_id.is_none());
        let html = seed.html.unwrap();
        assert!(html.contains("Forwarded message"));
        assert!(html.contains("Bob &lt;bob@y.com&gt;"));
        assert!(html.contains("<p>hi</p>"));
        assert!(html.contains("Date: Wed, 01 Jul 2026 00:00:00 GMT<br>"));
    }

    #[test]
    fn does_not_double_the_prefix_and_escapes_text_bodies() {
        let m = MessageRow { subject: "Fwd: Numbers".into(), body_html: None, body_text: Some("a < b\nc".into()), ..msg() };
        let seed = forward_seed(&m);
        assert_eq!(seed.subject.as_deref(), Some("Fwd: Numbers"));
        assert!(seed.html.unwrap().contains("<div>a &lt; b<br>c</div>"));
    }
}
