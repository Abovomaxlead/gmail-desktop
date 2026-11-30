//! The composer's message model, free of any UI: [`Draft`] is a snapshot of everything the user edited
//! (recipients, subject, Markdown body, signature and quoted blocks, attachments, labels, threading
//! headers) and converts to and from the backend's [`ComposeSeed`]/[`ComposePayload`].
//!
//! * `from_seed` opens a seed: the HTML of a reopened draft, a template or a forward becomes the
//!   Markdown body (see [`super::html_md`]) with the signature and quoted original split off
//!   ([`super::blocks`]); a brand-new message gets the account's signature.
//! * `to_payload` builds what `MailBackend::send` / `save_draft` take: `html` is the Markdown rendered
//!   by [`super::markdown::to_html`] followed by the signature and quoted blocks; `text` is the Markdown
//!   source (plus plain-text renderings of the two blocks).

use gn_core::address::format_address;
use gn_core::address_list::parse_address_list;
use gn_core::send_as::{SendAsAlias, find_alias, is_sendable_from};
use gn_core::{ComposeAttachment, ComposePayload, ComposeSeed};

use super::blocks::{QUOTE_ATTR, SIGNATURE_ATTR, split_seed, wrap_block};
use super::html_md::to_markdown;
use super::markdown::{escape_html, to_html};
use crate::html_render::parse_html;

/// Everything the user edited in one composer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    /// Bare From address.
    pub from: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    /// Markdown source of the editable body.
    pub body: String,
    /// Plain-text mode: the body is sent literally (no Markdown), like Gmail's "Plain text mode".
    pub plain_text: bool,
    pub signature_html: Option<String>,
    pub quoted_html: Option<String>,
    pub attachments: Vec<ComposeAttachment>,
    pub label_ids: Vec<String>,
    pub thread_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
    pub draft_id: Option<String>,
}

/// Splits an address list on commas outside double-quoted display names and `<...>`.
fn split_entries(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_quotes = false;
    let mut in_angle = false;
    for (i, ch) in s.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '<' if !in_quotes => in_angle = true,
            '>' if !in_quotes => in_angle = false,
            ',' | ';' if !in_quotes && !in_angle => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

/// An address list from a seed or typed string (`"Ada, L" <a@b>, c@d`), each entry in header form.
/// Unlike a strict parse this keeps entries that are not valid addresses (`bob`, `me@localhost`): the
/// field shows them as invalid chips for the user to fix instead of silently dropping what was typed.
pub fn parse_recipients(s: &str) -> Vec<String> {
    split_entries(s)
        .into_iter()
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(|e| match parse_address_list(e).into_iter().next() {
            Some(a) => format_address(a.name.as_deref(), &a.email),
            None => e.to_string(),
        })
        .collect()
}

fn non_empty(s: &Option<String>) -> Option<String> {
    s.as_ref().filter(|v| !v.is_empty()).cloned()
}

/// Whether a seed is the blank seed of "new message" (the only kind that receives the signature; a
/// reply, a forward, a draft or a `mailto:` link opens as the seed says).
pub fn is_blank_seed(seed: &ComposeSeed) -> bool {
    *seed == ComposeSeed::default()
}

impl Draft {
    /// Opens `seed`. `default_from` is the account's default alias, `new_signature` the signature a
    /// blank new message starts with.
    pub fn from_seed(seed: &ComposeSeed, default_from: &str, aliases: &[SendAsAlias], account_email: &str, new_signature: Option<&str>) -> Draft {
        // A reply carries the alias the mail arrived at; a seed naming an address that is no longer
        // sendable falls back to the default rather than queueing a send Gmail will reject.
        let from = match seed.from.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
            Some(f) if is_sendable_from(aliases, account_email, f) => f.to_string(),
            _ => default_from.to_string(),
        };
        let mut parts = split_seed(seed.html.as_deref().unwrap_or(""));
        // `<br><br>` at the head of a seed (forward) is room to type above the quoted header.
        let room = seed.html.as_deref().is_some_and(|h| h.starts_with("<br>"));
        let mut body = to_markdown(&parts.body_html);
        if room {
            body = format!("\n\n{body}");
        }
        if is_blank_seed(seed) && parts.signature_html.is_none() {
            parts.signature_html = new_signature.map(str::to_string).filter(|s| !s.trim().is_empty());
        }
        Draft {
            from,
            to: parse_recipients(seed.to.as_deref().unwrap_or("")),
            cc: parse_recipients(seed.cc.as_deref().unwrap_or("")),
            bcc: parse_recipients(seed.bcc.as_deref().unwrap_or("")),
            subject: seed.subject.clone().unwrap_or_default(),
            body,
            plain_text: false,
            signature_html: parts.signature_html,
            quoted_html: parts.quoted_html,
            attachments: seed.attachments.clone().unwrap_or_default(),
            label_ids: seed.label_ids.clone().unwrap_or_default(),
            thread_id: seed.thread_id.clone(),
            in_reply_to: non_empty(&seed.in_reply_to),
            references: non_empty(&seed.references),
            draft_id: seed.draft_id.clone(),
        }
    }

    /// Switches the From address. Gmail swaps the signature to the one belonging to the new alias; a
    /// message without a signature block (reply, forward, signature removed) is left alone rather than
    /// having one pushed into it, and an alias with no signature keeps the current block.
    pub fn set_from(&mut self, email: &str, aliases: &[SendAsAlias]) {
        self.from = email.to_string();
        if self.signature_html.is_some()
            && let Some(alias) = find_alias(aliases, email)
            && !alias.signature.trim().is_empty()
        {
            self.signature_html = Some(alias.signature);
        }
    }

    /// The HTML part: body, then signature, then the quoted original.
    pub fn html(&self) -> String {
        let mut html = if self.plain_text {
            if self.body.trim().is_empty() { String::new() } else { format!("<div>{}</div>", escape_html(&self.body).replace('\n', "<br>")) }
        } else {
            to_html(&self.body)
        };
        if let Some(sig) = &self.signature_html {
            html.push_str("<div><br></div>");
            html.push_str(&wrap_block(SIGNATURE_ATTR, sig));
        }
        if let Some(quoted) = &self.quoted_html {
            html.push_str("<div><br></div>");
            html.push_str(&wrap_block(QUOTE_ATTR, quoted));
        }
        html
    }

    /// The plain-text part: the Markdown source, the signature after Gmail's `-- ` delimiter, then the
    /// text of the quoted original.
    pub fn text(&self) -> String {
        let mut text = self.body.trim_end().to_string();
        if let Some(sig) = &self.signature_html {
            let sig = html_text(sig);
            if !sig.is_empty() {
                text.push_str("\n\n-- \n");
                text.push_str(&sig);
            }
        }
        if let Some(quoted) = &self.quoted_html {
            let quoted = html_text(quoted);
            if !quoted.is_empty() {
                text.push_str("\n\n");
                text.push_str(&quoted);
            }
        }
        text.trim_start_matches('\n').to_string()
    }

    /// The backend payload. `aliases` give the From header its display name (`Info Desk <info@corp>`).
    pub fn to_payload(&self, aliases: &[SendAsAlias]) -> ComposePayload {
        let from = match find_alias(aliases, &self.from) {
            Some(alias) => format_address(Some(&alias.display_name), &alias.email),
            None => self.from.clone(),
        };
        ComposePayload {
            from,
            to: self.to.clone(),
            cc: self.cc.clone(),
            bcc: self.bcc.clone(),
            subject: self.subject.clone(),
            text: self.text(),
            html: self.html(),
            attachments: self.attachments.clone(),
            thread_id: self.thread_id.clone(),
            in_reply_to: self.in_reply_to.clone(),
            references: self.references.clone(),
            draft_id: self.draft_id.clone(),
            label_ids: (!self.label_ids.is_empty()).then(|| self.label_ids.clone()),
        }
    }

    /// Whether anything worth saving was typed (an untouched composer never becomes a draft).
    pub fn is_blank(&self) -> bool {
        self.to.is_empty()
            && self.cc.is_empty()
            && self.bcc.is_empty()
            && self.subject.trim().is_empty()
            && self.body.trim().is_empty()
            && self.attachments.is_empty()
            && self.quoted_html.is_none()
    }
}

/// Plain text of an HTML fragment (links keep their text only).
pub fn html_text(html: &str) -> String {
    parse_html(html).plain_text().trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alias(email: &str, name: &str, primary: bool, signature: &str) -> SendAsAlias {
        SendAsAlias {
            email: email.into(),
            display_name: name.into(),
            is_primary: primary,
            is_default: primary,
            verified: true,
            signature: signature.into(),
        }
    }

    fn aliases() -> Vec<SendAsAlias> {
        vec![alias("me@corp.com", "Me", true, "<div>Me sig</div>"), alias("info@corp.com", "Info Desk", false, "<div>Info sig</div>")]
    }

    fn seed_to(to: &str) -> ComposeSeed {
        ComposeSeed { to: Some(to.into()), ..ComposeSeed::default() }
    }

    #[test]
    fn blank_seed_gets_the_signature_and_others_do_not() {
        let blank = Draft::from_seed(&ComposeSeed::default(), "me@corp.com", &aliases(), "me@corp.com", Some("<b>sig</b>"));
        assert_eq!(blank.signature_html.as_deref(), Some("<b>sig</b>"));
        let reply = Draft::from_seed(&seed_to("a@b.com"), "me@corp.com", &aliases(), "me@corp.com", Some("<b>sig</b>"));
        assert!(reply.signature_html.is_none());
        let empty_sig = Draft::from_seed(&ComposeSeed::default(), "me@corp.com", &aliases(), "me@corp.com", Some("  "));
        assert!(empty_sig.signature_html.is_none());
    }

    #[test]
    fn from_seed_keeps_a_sendable_alias_and_drops_an_unknown_one() {
        let mut seed = seed_to("a@b.com");
        seed.from = Some("info@corp.com".into());
        assert_eq!(Draft::from_seed(&seed, "me@corp.com", &aliases(), "me@corp.com", None).from, "info@corp.com");
        seed.from = Some("stranger@evil.com".into());
        assert_eq!(Draft::from_seed(&seed, "me@corp.com", &aliases(), "me@corp.com", None).from, "me@corp.com");
    }

    #[test]
    fn lenient_recipients_keep_invalid_entries_and_split_on_semicolons() {
        assert_eq!(parse_recipients("bob; me@localhost , Ann <ann@x.com>"), vec!["bob", "me@localhost", "Ann <ann@x.com>"]);
        assert!(parse_recipients("  , ;").is_empty());
    }

    #[test]
    fn recipients_survive_quoted_commas() {
        let d = Draft::from_seed(&seed_to("\"Lovelace, Ada\" <ada@x.com>, bob@y.com"), "me@corp.com", &[], "me@corp.com", None);
        assert_eq!(d.to, vec!["\"Lovelace, Ada\" <ada@x.com>".to_string(), "bob@y.com".to_string()]);
    }

    #[test]
    fn reopened_draft_splits_signature_and_quote_back_out() {
        let html = format!("<div>Hello <b>you</b></div>{}{}", wrap_block(QUOTE_ATTR, "<p>orig</p>"), wrap_block(SIGNATURE_ATTR, "<i>sig</i>"));
        let seed = ComposeSeed { html: Some(html), draft_id: Some("d1".into()), ..ComposeSeed::default() };
        let d = Draft::from_seed(&seed, "me@corp.com", &[], "me@corp.com", Some("ignored"));
        assert_eq!(d.body, "Hello **you**");
        assert_eq!(d.signature_html.as_deref(), Some("<i>sig</i>"));
        assert_eq!(d.quoted_html.as_deref(), Some("<p>orig</p>"));
        assert_eq!(d.draft_id.as_deref(), Some("d1"));
    }

    #[test]
    fn forward_seed_keeps_room_above_the_header_and_quotes_the_original() {
        let seed = ComposeSeed {
            subject: Some("Fwd: x".into()),
            html: Some("<br><br>---------- Forwarded message ----------<br>From: Bob<br>Date: d<br>Subject: x<br>To: me<br><br><p>orig</p>".into()),
            ..ComposeSeed::default()
        };
        let d = Draft::from_seed(&seed, "me@corp.com", &[], "me@corp.com", Some("sig"));
        assert!(d.body.starts_with("\n\n---------- Forwarded message ----------\nFrom: Bob"), "{:?}", d.body);
        assert_eq!(d.quoted_html.as_deref(), Some("<p>orig</p>"));
        assert!(d.signature_html.is_none());
    }

    #[test]
    fn payload_html_and_text() {
        let d = Draft {
            from: "info@corp.com".into(),
            to: vec!["a@b.com".into()],
            subject: "Hi".into(),
            body: "Hello **there**\n\nBye".into(),
            signature_html: Some("<div>Info sig</div>".into()),
            quoted_html: Some("<p>orig</p>".into()),
            thread_id: Some("t1".into()),
            in_reply_to: Some("<m@x>".into()),
            references: Some("<r@x> <m@x>".into()),
            label_ids: vec!["Label_1".into()],
            draft_id: Some("d9".into()),
            ..Draft::default()
        };
        let p = d.to_payload(&aliases());
        assert_eq!(p.from, "Info Desk <info@corp.com>");
        assert_eq!(p.to, vec!["a@b.com"]);
        assert_eq!(p.subject, "Hi");
        assert!(p.html.starts_with("<div>Hello <strong>there</strong></div>\n<div><br></div>\n<div>Bye</div>"), "{}", p.html);
        assert!(p.html.contains("<div data-signature=\"1\"><div>Info sig</div></div>"), "{}", p.html);
        assert!(p.html.ends_with("<div data-compose-quoted=\"1\"><p>orig</p></div>"), "{}", p.html);
        assert!(p.text.starts_with("Hello **there**\n\nBye\n\n-- \nInfo sig\n\norig"), "{:?}", p.text);
        assert_eq!(p.thread_id.as_deref(), Some("t1"));
        assert_eq!(p.in_reply_to.as_deref(), Some("<m@x>"));
        assert_eq!(p.references.as_deref(), Some("<r@x> <m@x>"));
        assert_eq!(p.label_ids, Some(vec!["Label_1".to_string()]));
        assert_eq!(p.draft_id.as_deref(), Some("d9"));
    }

    #[test]
    fn payload_without_alias_info_uses_the_bare_address_and_omits_empty_options() {
        let d = Draft { from: "me@corp.com".into(), to: vec!["a@b.com".into()], body: "x".into(), ..Draft::default() };
        let p = d.to_payload(&[]);
        assert_eq!(p.from, "me@corp.com");
        assert!(p.label_ids.is_none());
        assert!(p.thread_id.is_none());
        assert!(p.in_reply_to.is_none());
        assert_eq!(p.html, "<div>x</div>");
    }

    #[test]
    fn plain_text_mode_escapes_and_keeps_newlines() {
        let d = Draft { body: "a <b> *x*\nb".into(), plain_text: true, ..Draft::default() };
        assert_eq!(d.html(), "<div>a &lt;b&gt; *x*<br>b</div>");
        assert_eq!(d.text(), "a <b> *x*\nb");
    }

    #[test]
    fn switching_from_swaps_only_an_existing_signature() {
        let mut d = Draft { signature_html: Some("<div>Me sig</div>".into()), ..Draft::default() };
        d.set_from("info@corp.com", &aliases());
        assert_eq!(d.from, "info@corp.com");
        assert_eq!(d.signature_html.as_deref(), Some("<div>Info sig</div>"));
        let mut none = Draft::default();
        none.set_from("info@corp.com", &aliases());
        assert!(none.signature_html.is_none());
        let mut blank_alias = aliases();
        blank_alias[1].signature = "  ".into();
        let mut keep = Draft { signature_html: Some("<div>Me sig</div>".into()), ..Draft::default() };
        keep.set_from("info@corp.com", &blank_alias);
        assert_eq!(keep.signature_html.as_deref(), Some("<div>Me sig</div>"));
    }

    #[test]
    fn draft_round_trips_through_payload_and_seed() {
        let d = Draft {
            from: "me@corp.com".into(),
            to: vec!["Ada <a@b.com>".into()],
            cc: vec!["c@d.com".into()],
            subject: "Plans".into(),
            body: "Dear Ada,\n\n- one\n- two\n\nSee [site](https://x.example).".into(),
            signature_html: Some("<div>Me sig</div>".into()),
            ..Draft::default()
        };
        let payload = d.to_payload(&[]);
        let seed = gn_core::reply::payload_to_seed(&payload);
        let back = Draft::from_seed(&seed, "me@corp.com", &[], "me@corp.com", None);
        assert_eq!(back.body, d.body);
        assert_eq!(back.to, d.to);
        assert_eq!(back.cc, d.cc);
        assert_eq!(back.subject, d.subject);
        assert_eq!(back.signature_html, d.signature_html);
        assert_eq!(back.to_payload(&[]).html, payload.html);
    }

    #[test]
    fn blank_detection() {
        assert!(Draft::default().is_blank());
        assert!(!Draft { subject: "x".into(), ..Draft::default() }.is_blank());
        assert!(Draft { signature_html: Some("sig".into()), ..Draft::default() }.is_blank());
    }
}
