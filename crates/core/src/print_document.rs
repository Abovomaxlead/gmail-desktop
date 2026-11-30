//! Builds the printable HTML document for an open conversation (Ctrl+P, outlook
//! scheme). Pure — the caller hands the generated HTML to a print surface.
//! Bodies reuse the reader's safety rails: `strip_active_markup` for HTML (no
//! `<meta>`/`<base>` refresh or re-target tricks), escaping for text and every
//! header line. Script-less CSP like the reader, but remote images are allowed
//! — printing is an explicit user action on a conversation the user is viewing.

use chrono::{DateTime, Local};

use crate::address::{display_name, email_of};
use crate::html::strip_active_markup;
use crate::translate::Translate;
use crate::types::{MessageRow, ThreadRow};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Local-time header date line (locale-neutral).
fn when(epoch_ms: i64) -> String {
    DateTime::from_timestamp_millis(epoch_ms)
        .map(|d| d.with_timezone(&Local).format("%a %d %b %Y %H:%M").to_string())
        .unwrap_or_default()
}

pub fn build_print_document(thread: &ThreadRow, messages: &[MessageRow], t: Translate) -> String {
    let subject = if thread.subject.is_empty() { t("common.noSubject", &[]) } else { thread.subject.clone() };
    let sections: Vec<String> = messages
        .iter()
        .map(|m| {
            let name = display_name(&m.from);
            let email = email_of(&m.from);
            let cc = if m.cc.is_empty() {
                String::new()
            } else {
                format!("<div>{}</div>", esc(&t("reader.ccLine", &[("value", &m.cc)])))
            };
            let body = match &m.body_html {
                Some(html) => strip_active_markup(html),
                None => format!("<pre>{}</pre>", esc(m.body_text.as_deref().unwrap_or(""))),
            };
            [
                "<section>".to_string(),
                "<div class=\"hdr\">".to_string(),
                format!("<div><strong>{}</strong></div>", esc(&t("reader.fromLine", &[("name", &name), ("email", &email)]))),
                format!("<div>{}</div>", esc(&t("reader.toLine", &[("value", &m.to)]))),
                cc,
                format!("<div>{}</div>", esc(&when(m.header_date.unwrap_or(m.date)))),
                "</div>".to_string(),
                body,
                "</section>".to_string(),
            ]
            .concat()
        })
        .collect();

    let mut parts: Vec<String> = vec![
        "<!doctype html><html><head><meta charset=\"utf-8\">".into(),
        "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src * data:; style-src 'unsafe-inline'\">".into(),
        format!("<title>{}</title>", esc(&subject)),
        "<style>".into(),
        "body{margin:24px;font-family:system-ui;font-size:13px;line-height:1.6;color:#202124}".into(),
        "h1{font-size:18px;margin:0 0 16px}".into(),
        "section{border-top:1px solid #ddd;padding:12px 0}".into(),
        ".hdr{margin-bottom:10px;color:#5f6368}".into(),
        "pre{white-space:pre-wrap;font-family:inherit}".into(),
        "img{max-width:100%}".into(),
        "</style></head><body>".into(),
        format!("<h1>{}</h1>", esc(&subject)),
    ];
    parts.extend(sections);
    parts.push("</body></html>".into());
    parts.concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::test_en::t;

    fn msg(id: &str, f: impl FnOnce(&mut MessageRow)) -> MessageRow {
        let mut m = MessageRow {
            id: id.into(),
            thread_id: "t1".into(),
            from: "Ada <ada@x.com>".into(),
            to: "me@x.com".into(),
            cc: String::new(),
            subject: "s".into(),
            date: 1_700_000_000_000,
            header_date: None,
            message_id_header: String::new(),
            references_header: String::new(),
            body_html: None,
            body_text: None,
            attachments: vec![],
            label_ids: vec![],
        };
        f(&mut m);
        m
    }

    fn thread(subject: &str) -> ThreadRow {
        ThreadRow {
            id: "t1".into(),
            snippet: String::new(),
            subject: subject.into(),
            participants: String::new(),
            last_message_at: 1,
            unread: false,
            label_ids: vec!["INBOX".into()],
        }
    }

    fn text_msg(id: &str, body: &str) -> MessageRow {
        msg(id, |m| m.body_text = Some(body.into()))
    }

    #[test]
    fn subject_lands_escaped_in_title_and_heading_and_empty_falls_back() {
        let doc = build_print_document(&thread("Q3 <review>"), &[text_msg("m1", "hi")], &t);
        assert!(doc.contains("<title>Q3 &lt;review&gt;</title>"));
        assert!(doc.contains("<h1>Q3 &lt;review&gt;</h1>"));
        let untitled = build_print_document(&thread(""), &[text_msg("m1", "hi")], &t);
        assert!(untitled.contains(&format!("<h1>{}</h1>", t("common.noSubject", &[]))));
    }

    #[test]
    fn header_lines_are_localised_and_escaped_with_cc_only_when_present() {
        let with_cc = msg("m1", |m| {
            m.cc = "x@y.z".into();
            m.body_text = Some("hi".into());
        });
        let doc = build_print_document(&thread("s"), &[with_cc], &t);
        assert!(doc.contains("from: Ada &lt;ada@x.com&gt;"));
        assert!(doc.contains(&t("reader.toLine", &[("value", "me@x.com")])));
        assert!(doc.contains(&t("reader.ccLine", &[("value", "x@y.z")])));
        let no_cc = build_print_document(&thread("s"), &[text_msg("m1", "hi")], &t);
        assert!(!no_cc.contains("cc:"));
    }

    #[test]
    fn html_bodies_keep_markup_but_lose_meta_and_base() {
        let m = msg("m1", |m| {
            m.body_html = Some("<meta http-equiv=\"refresh\" content=\"0\"><base href=\"https://evil\"><p>Hello</p>".into())
        });
        let doc = build_print_document(&thread("s"), &[m], &t);
        assert!(doc.contains("<p>Hello</p>"));
        assert!(!doc.contains("http-equiv=\"refresh\""));
        assert!(!doc.contains("<base href=\"https://evil\""));
    }

    #[test]
    fn text_bodies_are_escaped_inside_pre() {
        let doc = build_print_document(&thread("s"), &[text_msg("m1", "a < b & <script>")], &t);
        assert!(doc.contains("<pre>a &lt; b &amp; &lt;script&gt;</pre>"));
    }

    #[test]
    fn every_message_becomes_one_section_and_the_document_carries_a_scriptless_csp() {
        let doc = build_print_document(&thread("s"), &[text_msg("m1", "one"), text_msg("m2", "two")], &t);
        assert_eq!(doc.matches("<section>").count(), 2);
        assert!(doc.contains("default-src 'none'"));
        assert!(doc.contains("img-src * data:"));
    }
}
