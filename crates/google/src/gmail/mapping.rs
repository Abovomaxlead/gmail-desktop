//! Maps raw Gmail API message/thread payloads into gn-core's `MessageRow` and
//! `ThreadRow` for storage/display. Handles MIME part traversal (recursively
//! collecting parts to find text/html and text/plain bodies and attachment
//! metadata), base64url decoding, header lookup, and header-date parsing.

use std::sync::LazyLock;

use chrono::DateTime;
use gn_core::address::display_name;
use gn_core::{AttachmentMeta, MessageRow, ThreadRow};
use regex::Regex;

use super::api_types::{GmailApiMessage, GmailApiThread, GmailHeader, GmailPart};
use crate::b64::decode_base64url_string;

pub use crate::b64::decode_base64url_string as decode_base64_url;

/// First header named `name` (case-insensitive), or `""`.
pub fn header_value(headers: Option<&[GmailHeader]>, name: &str) -> String {
    headers
        .and_then(|hs| hs.iter().find(|h| h.name.eq_ignore_ascii_case(name)))
        .map(|h| h.value.clone())
        .unwrap_or_default()
}

/// Pre-order walk: a part, then its children.
fn collect_parts<'a>(part: Option<&'a GmailPart>, out: &mut Vec<&'a GmailPart>) {
    let Some(part) = part else { return };
    out.push(part);
    for p in part.parts.iter().flatten() {
        collect_parts(Some(p), out);
    }
}

static LEADING_WEEKDAY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*[A-Za-z]{3,9}\s*,\s*").unwrap());
static COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\([^()]*\)").unwrap());

/// Epoch milliseconds of an RFC 2822 `Date` header (or an ISO-8601 stamp);
/// `None` when absent or unparseable. Like `Date.parse`, a wrong weekday name
/// and a trailing `(UTC)` comment are tolerated.
pub fn parse_header_date(value: &str) -> Option<i64> {
    if value.trim().is_empty() {
        return None;
    }
    let cleaned = COMMENT.replace_all(value, "");
    let cleaned = cleaned.trim();
    let no_weekday = LEADING_WEEKDAY.replace(cleaned, "");
    DateTime::parse_from_rfc2822(&no_weekday)
        .or_else(|_| DateTime::parse_from_rfc2822(cleaned))
        .or_else(|_| DateTime::parse_from_rfc3339(cleaned))
        .ok()
        .map(|d| d.timestamp_millis())
}

pub fn map_message(m: &GmailApiMessage) -> MessageRow {
    let headers = m.payload.as_ref().and_then(|p| p.headers.as_deref());
    let mut parts = Vec::new();
    collect_parts(m.payload.as_ref(), &mut parts);

    let body_of = |mime: &str| -> Option<String> {
        parts
            .iter()
            .find(|p| {
                p.mime_type == mime
                    && p.filename.as_deref().is_none_or(str::is_empty)
                    && p.body.as_ref().and_then(|b| b.data.as_deref()).is_some_and(|d| !d.is_empty())
            })
            .and_then(|p| p.body.as_ref()?.data.as_deref())
            .map(decode_base64url_string)
    };

    let attachments = parts
        .iter()
        .filter_map(|p| {
            let filename = p.filename.as_deref().filter(|f| !f.is_empty())?;
            let body = p.body.as_ref()?;
            let attachment_id = body.attachment_id.as_deref().filter(|a| !a.is_empty())?;
            Some(AttachmentMeta {
                filename: filename.to_owned(),
                mime_type: p.mime_type.clone(),
                size_bytes: body.size.unwrap_or(0),
                attachment_id: attachment_id.to_owned(),
            })
        })
        .collect();

    MessageRow {
        id: m.id.clone(),
        thread_id: m.thread_id.clone(),
        from: header_value(headers, "From"),
        to: header_value(headers, "To"),
        cc: header_value(headers, "Cc"),
        subject: header_value(headers, "Subject"),
        date: m.internal_date.as_deref().and_then(|d| d.trim().parse().ok()).unwrap_or(0),
        header_date: parse_header_date(&header_value(headers, "Date")),
        message_id_header: header_value(headers, "Message-ID"),
        references_header: header_value(headers, "References"),
        body_html: body_of("text/html"),
        body_text: body_of("text/plain"),
        attachments,
        label_ids: m.label_ids.clone().unwrap_or_default(),
    }
}

/// Thread row (subject of the first message, snippet of the last, union of the
/// messages' labels in first-seen order) plus every mapped message.
pub fn map_thread(t: &GmailApiThread) -> (ThreadRow, Vec<MessageRow>) {
    let api_messages = t.messages.as_deref().unwrap_or_default();
    let messages: Vec<MessageRow> = api_messages.iter().map(map_message).collect();

    let mut label_ids: Vec<String> = Vec::new();
    for l in api_messages.iter().flat_map(|m| m.label_ids.iter().flatten()) {
        if !label_ids.contains(l) {
            label_ids.push(l.clone());
        }
    }
    let mut names: Vec<String> = Vec::new();
    for n in messages.iter().map(|r| display_name(&r.from)).filter(|n| !n.is_empty()) {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    let thread = ThreadRow {
        id: t.id.clone(),
        snippet: api_messages.last().and_then(|m| m.snippet.clone()).unwrap_or_default(),
        subject: messages.first().map(|m| m.subject.clone()).unwrap_or_default(),
        participants: names.join(", "),
        last_message_at: messages.iter().map(|r| r.date).fold(0, i64::max),
        unread: label_ids.iter().any(|l| l == "UNREAD"),
        label_ids,
    };
    (thread, messages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::b64::encode_base64url;
    use serde_json::json;

    fn b64(s: &str) -> String {
        encode_base64url(s.as_bytes())
    }

    /// Fixture: a full two-message thread (multipart MIME, text + HTML + attachment).
    fn thread_full() -> GmailApiThread {
        serde_json::from_value(json!({
            "id": "t1",
            "messages": [
                {
                    "id": "m1", "threadId": "t1", "labelIds": ["INBOX"],
                    "snippet": "First message", "internalDate": "1720000000000",
                    "payload": {
                        "mimeType": "multipart/alternative",
                        "headers": [
                            {"name": "From", "value": "\"Ada Lovelace\" <ada@example.com>"},
                            {"name": "To", "value": "luca.manuel@abovomaxlead.nl"},
                            {"name": "Subject", "value": "Quarterly numbers"},
                            {"name": "Message-ID", "value": "<msg-1@example.com>"}
                        ],
                        "parts": [
                            {"mimeType": "text/plain", "body": {"data": b64("Hello plain")}},
                            {"mimeType": "text/html", "body": {"data": b64("<p>Hello <b>html</b></p>")}}
                        ]
                    }
                },
                {
                    "id": "m2", "threadId": "t1", "labelIds": ["INBOX", "UNREAD"],
                    "snippet": "Latest reply", "internalDate": "1720000100000",
                    "payload": {
                        "mimeType": "multipart/mixed",
                        "headers": [
                            {"name": "From", "value": "bob@example.com"},
                            {"name": "To", "value": "\"Ada Lovelace\" <ada@example.com>"},
                            {"name": "Cc", "value": "luca.manuel@abovomaxlead.nl"},
                            {"name": "Subject", "value": "Re: Quarterly numbers"},
                            {"name": "Message-ID", "value": "<msg-2@example.com>"},
                            {"name": "References", "value": "<msg-1@example.com>"},
                            {"name": "Date", "value": "Tue, 03 Jul 2024 10:15:00 +0000"}
                        ],
                        "parts": [
                            {"mimeType": "multipart/alternative", "parts": [
                                {"mimeType": "text/plain", "body": {"data": b64("Reply plain")}},
                                {"mimeType": "text/html", "body": {"data": b64("<p>Reply html</p>")}}
                            ]},
                            {"mimeType": "application/pdf", "filename": "q3.pdf",
                             "body": {"attachmentId": "att-1", "size": 12345}}
                        ]
                    }
                }
            ]
        }))
        .unwrap()
    }

    fn thread_metadata() -> GmailApiThread {
        serde_json::from_value(json!({
            "id": "t1",
            "messages": [{
                "id": "m1", "threadId": "t1", "labelIds": ["INBOX", "UNREAD"],
                "snippet": "First message", "internalDate": "1720000000000",
                "payload": {
                    "mimeType": "multipart/alternative",
                    "headers": [
                        {"name": "From", "value": "\"Ada Lovelace\" <ada@example.com>"},
                        {"name": "To", "value": "luca.manuel@abovomaxlead.nl"},
                        {"name": "Subject", "value": "Quarterly numbers"}
                    ]
                }
            }]
        }))
        .unwrap()
    }

    fn bare(headers: Vec<GmailHeader>) -> GmailApiMessage {
        GmailApiMessage {
            id: "x".into(),
            thread_id: "t".into(),
            internal_date: Some("1720000000000".into()),
            payload: Some(GmailPart { mime_type: "text/plain".into(), headers: Some(headers), ..Default::default() }),
            ..Default::default()
        }
    }

    fn header(name: &str, value: &str) -> GmailHeader {
        GmailHeader { name: name.into(), value: value.into() }
    }

    #[test]
    fn decode_base64url_round_trips_utf8() {
        assert_eq!(decode_base64_url(&encode_base64url("héllo ✓".as_bytes())), "héllo ✓");
    }

    #[test]
    fn header_value_is_case_insensitive_and_defaults_to_empty() {
        let headers = vec![header("Message-ID", "<x@y>")];
        assert_eq!(header_value(Some(&headers), "message-id"), "<x@y>");
        assert_eq!(header_value(Some(&headers), "Subject"), "");
        assert_eq!(header_value(None, "Subject"), "");
    }

    #[test]
    fn map_message_extracts_headers_bodies_and_attachment_metadata() {
        let t = thread_full();
        let m = map_message(&t.messages.as_ref().unwrap()[1]);
        assert_eq!(m.id, "m2");
        assert_eq!(m.thread_id, "t1");
        assert_eq!(m.from, "bob@example.com");
        assert_eq!(m.cc, "luca.manuel@abovomaxlead.nl");
        assert_eq!(m.date, 1720000100000);
        assert_eq!(m.message_id_header, "<msg-2@example.com>");
        assert_eq!(m.references_header, "<msg-1@example.com>");
        // The fixture's weekday ("Tue" for a Wednesday) is wrong on purpose: it must be ignored.
        assert_eq!(m.header_date, Some(1_720_001_700_000));
        assert_eq!(m.body_text.as_deref(), Some("Reply plain"));
        assert_eq!(m.body_html.as_deref(), Some("<p>Reply html</p>"));
        assert_eq!(
            m.attachments,
            vec![AttachmentMeta {
                filename: "q3.pdf".into(),
                mime_type: "application/pdf".into(),
                size_bytes: 12345,
                attachment_id: "att-1".into()
            }]
        );
        assert_eq!(m.label_ids, vec!["INBOX", "UNREAD"]);
    }

    #[test]
    fn map_message_parses_the_rfc822_date_header() {
        let m = map_message(&bare(vec![header("Date", "Wed, 21 Oct 2015 07:28:00 GMT")]));
        assert_eq!(m.header_date, Some(1_445_412_480_000));
    }

    #[test]
    fn header_date_tolerates_comments_offsets_and_iso() {
        assert_eq!(parse_header_date("Wed, 21 Oct 2015 09:28:00 +0200 (CEST)"), Some(1_445_412_480_000));
        assert_eq!(parse_header_date("21 Oct 2015 07:28:00 +0000"), Some(1_445_412_480_000));
        assert_eq!(parse_header_date("2015-10-21T07:28:00Z"), Some(1_445_412_480_000));
    }

    #[test]
    fn map_message_header_date_is_none_when_absent_or_unparseable() {
        assert_eq!(map_message(&bare(vec![header("From", "a@b.c")])).header_date, None);
        assert_eq!(map_message(&bare(vec![header("Date", "not a date")])).header_date, None);
    }

    #[test]
    fn bodies_with_a_filename_are_attachments_not_bodies() {
        let m = GmailApiMessage {
            id: "m".into(),
            payload: Some(GmailPart {
                mime_type: "multipart/mixed".into(),
                parts: Some(vec![
                    GmailPart {
                        mime_type: "text/plain".into(),
                        filename: Some("notes.txt".into()),
                        body: Some(crate::gmail::api_types::GmailPartBody {
                            data: Some(b64("attached")),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    GmailPart {
                        mime_type: "text/plain".into(),
                        filename: Some(String::new()),
                        body: Some(crate::gmail::api_types::GmailPartBody {
                            data: Some(b64("body")),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                ]),
                ..Default::default()
            }),
            ..Default::default()
        };
        let row = map_message(&m);
        assert_eq!(row.body_text.as_deref(), Some("body"));
        assert!(row.attachments.is_empty(), "no attachmentId, so not listed");
        assert_eq!(row.date, 0);
    }

    #[test]
    fn map_thread_aggregates_subject_participants_unread_and_labels() {
        let (thread, messages) = map_thread(&thread_full());
        assert_eq!(messages.len(), 2);
        assert_eq!(thread.id, "t1");
        assert_eq!(thread.subject, "Quarterly numbers");
        assert_eq!(thread.snippet, "Latest reply");
        assert_eq!(thread.last_message_at, 1720000100000);
        assert!(thread.unread);
        let mut labels = thread.label_ids.clone();
        labels.sort();
        assert_eq!(labels, vec!["INBOX", "UNREAD"]);
        assert_eq!(thread.participants, "Ada Lovelace, bob@example.com");
    }

    #[test]
    fn map_thread_works_on_metadata_format_threads() {
        let (thread, messages) = map_thread(&thread_metadata());
        assert_eq!(thread.subject, "Quarterly numbers");
        assert!(thread.unread);
        assert_eq!(messages[0].body_html, None);
        assert_eq!(messages[0].body_text, None);
    }

    #[test]
    fn map_thread_of_an_empty_thread_is_blank() {
        let (thread, messages) = map_thread(&GmailApiThread { id: "t".into(), messages: None });
        assert!(messages.is_empty());
        assert_eq!(thread.snippet, "");
        assert_eq!(thread.last_message_at, 0);
        assert!(!thread.unread);
    }
}
