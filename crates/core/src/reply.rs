//! Builds the reply/reply-all seed (to/cc/subject/threading headers/From alias)
//! for a message, excluding the current account's own address and its send-as
//! aliases and deduping recipients, plus the conversion from a stored
//! `ComposePayload` back into a `ComposeSeed` for reopening a draft.

use std::collections::HashSet;

use crate::address::{email_of, split_addresses};
use crate::send_as::{SendAsAlias, alias_for_reply};
use crate::types::{ComposePayload, ComposeSeed, MessageRow, ThreadRow};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplySeed {
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub thread_id: String,
    pub in_reply_to: String,
    pub references: String,
    /// The alias the reply should go out from (bare email).
    pub from: String,
}

fn has_re_prefix(subject: &str) -> bool {
    subject.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("re:"))
}

/// Build a reply. `aliases` are the account's sendable send-as aliases: they
/// decide which address the reply leaves from (the one the original was
/// addressed to) and they are excluded from the recipients alongside the
/// account's own address — without them a reply-all to mail that arrived at
/// info@ would be addressed back to info@.
pub fn reply_draft(
    msg: &MessageRow,
    thread: &ThreadRow,
    self_email: &str,
    all: bool,
    aliases: &[SendAsAlias],
) -> ReplySeed {
    let mut ours: HashSet<String> = HashSet::new();
    ours.insert(self_email.to_lowercase());
    ours.extend(aliases.iter().map(|a| a.email.to_lowercase()));
    let not_self = |addr: &String| !ours.contains(&email_of(addr));

    let to: Vec<String> = if all {
        let mut v = vec![msg.from.clone()];
        v.extend(split_addresses(&msg.to));
        dedupe(v.into_iter().filter(not_self).collect())
    } else {
        vec![msg.from.clone()]
    };
    let to_emails: HashSet<String> = to.iter().map(|a| email_of(a)).collect();
    let cc: Vec<String> = if all {
        dedupe(split_addresses(&msg.cc).into_iter().filter(not_self).collect())
            .into_iter()
            .filter(|a| !to_emails.contains(&email_of(a)))
            .collect()
    } else {
        Vec::new()
    };

    let mut recipients = split_addresses(&msg.to);
    recipients.extend(split_addresses(&msg.cc));

    ReplySeed {
        to: to.join(", "),
        cc: cc.join(", "),
        subject: if has_re_prefix(&thread.subject) {
            thread.subject.clone()
        } else {
            format!("Re: {}", thread.subject)
        },
        thread_id: thread.id.clone(),
        in_reply_to: msg.message_id_header.clone(),
        references: [msg.references_header.as_str(), msg.message_id_header.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        from: alias_for_reply(aliases, &recipients, self_email),
    }
}

/// Re-opens a stored payload in the composer. Stored payloads hold a full
/// header form ("Name <a@b>"); the composer's picker works in bare addresses,
/// so a reopened draft keeps its alias as `email_of(from)`.
pub fn payload_to_seed(p: &ComposePayload) -> ComposeSeed {
    ComposeSeed {
        from: Some(email_of(&p.from)),
        to: Some(p.to.join(", ")),
        cc: Some(p.cc.join(", ")),
        bcc: Some(p.bcc.join(", ")),
        subject: Some(p.subject.clone()),
        html: Some(p.html.clone()),
        attachments: Some(p.attachments.clone()),
        thread_id: p.thread_id.clone(),
        in_reply_to: p.in_reply_to.clone(),
        references: p.references.clone(),
        label_ids: p.label_ids.clone(),
        ..ComposeSeed::default()
    }
}

/// Keeps the first occurrence of each address (compared by bare lowercase email).
fn dedupe(addrs: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    addrs.into_iter().filter(|a| seen.insert(email_of(a))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg() -> MessageRow {
        MessageRow {
            id: "m2".into(),
            thread_id: "t1".into(),
            from: "\"Ada Lovelace\" <ada@example.com>".into(),
            to: "me@mine.com, bob@example.com".into(),
            cc: "carol@example.com, me@mine.com".into(),
            subject: "Re: Quarterly numbers".into(),
            date: 1_720_000_100_000,
            header_date: None,
            message_id_header: "<msg-2@example.com>".into(),
            references_header: "<msg-1@example.com>".into(),
            body_html: None,
            body_text: None,
            attachments: vec![],
            label_ids: vec!["INBOX".into()],
        }
    }

    fn thread() -> ThreadRow {
        ThreadRow {
            id: "t1".into(),
            snippet: String::new(),
            subject: "Quarterly numbers".into(),
            participants: String::new(),
            last_message_at: 0,
            unread: false,
            label_ids: vec!["INBOX".into()],
        }
    }

    fn alias(email: &str) -> SendAsAlias {
        SendAsAlias {
            email: email.into(),
            display_name: String::new(),
            is_primary: false,
            is_default: false,
            verified: true,
            signature: String::new(),
        }
    }

    #[test]
    fn plain_reply_targets_only_the_sender_and_threads_correctly() {
        let d = reply_draft(&msg(), &thread(), "me@mine.com", false, &[]);
        assert_eq!(d.to, "\"Ada Lovelace\" <ada@example.com>");
        assert_eq!(d.cc, "");
        assert_eq!(d.subject, "Re: Quarterly numbers");
        assert_eq!(d.thread_id, "t1");
        assert_eq!(d.in_reply_to, "<msg-2@example.com>");
        assert_eq!(d.references, "<msg-1@example.com> <msg-2@example.com>");
    }

    #[test]
    fn reply_all_includes_to_and_cc_minus_self() {
        let d = reply_draft(&msg(), &thread(), "me@mine.com", true, &[]);
        assert_eq!(d.to, "\"Ada Lovelace\" <ada@example.com>, bob@example.com");
        assert_eq!(d.cc, "carol@example.com");
    }

    #[test]
    fn subject_gains_a_single_re_prefix() {
        let plain = ThreadRow { subject: "Quarterly numbers".into(), ..thread() };
        assert_eq!(reply_draft(&msg(), &plain, "me@mine.com", false, &[]).subject, "Re: Quarterly numbers");
        let already = ThreadRow { subject: "Re: Quarterly numbers".into(), ..thread() };
        assert_eq!(reply_draft(&msg(), &already, "me@mine.com", false, &[]).subject, "Re: Quarterly numbers");
        let upper = ThreadRow { subject: "RE: x".into(), ..thread() };
        assert_eq!(reply_draft(&msg(), &upper, "me@mine.com", false, &[]).subject, "RE: x");
    }

    #[test]
    fn references_falls_back_to_just_the_message_id() {
        let m = MessageRow { references_header: String::new(), ..msg() };
        assert_eq!(reply_draft(&m, &thread(), "me@mine.com", false, &[]).references, "<msg-2@example.com>");
    }

    #[test]
    fn reply_all_cc_drops_addresses_already_in_to_even_with_different_formatting() {
        let m = MessageRow {
            to: "me@mine.com, \"Bob Example\" <bob@example.com>".into(),
            cc: "bob@example.com, carol@example.com".into(),
            ..msg()
        };
        let d = reply_draft(&m, &thread(), "me@mine.com", true, &[]);
        assert_eq!(d.to, "\"Ada Lovelace\" <ada@example.com>, \"Bob Example\" <bob@example.com>");
        assert_eq!(d.cc, "carol@example.com");
    }

    fn to_info() -> MessageRow {
        MessageRow { to: "info@mine.com, bob@example.com".into(), cc: String::new(), ..msg() }
    }

    fn aliases() -> Vec<SendAsAlias> {
        vec![SendAsAlias { is_primary: true, ..alias("me@mine.com") }, alias("info@mine.com")]
    }

    #[test]
    fn from_is_the_account_when_there_are_no_aliases() {
        assert_eq!(reply_draft(&msg(), &thread(), "me@mine.com", false, &[]).from, "me@mine.com");
    }

    #[test]
    fn reply_answers_from_the_alias_the_mail_arrived_at() {
        assert_eq!(reply_draft(&to_info(), &thread(), "me@mine.com", false, &aliases()).from, "info@mine.com");
    }

    #[test]
    fn reply_falls_back_to_the_default_alias_for_mail_addressed_elsewhere() {
        let list = vec![
            SendAsAlias { is_primary: true, ..alias("me@mine.com") },
            SendAsAlias { is_default: true, ..alias("info@mine.com") },
        ];
        let m = MessageRow { to: "someone@else.com".into(), cc: String::new(), ..msg() };
        assert_eq!(reply_draft(&m, &thread(), "me@mine.com", false, &list).from, "info@mine.com");
    }

    #[test]
    fn reply_all_never_addresses_the_reply_back_to_one_of_our_aliases() {
        let seed = reply_draft(&to_info(), &thread(), "me@mine.com", true, &aliases());
        assert_eq!(seed.to, "\"Ada Lovelace\" <ada@example.com>, bob@example.com");
        assert!(!seed.to.contains("info@mine.com"));
    }

    #[test]
    fn reply_all_still_drops_an_alias_that_appears_in_cc() {
        let m = MessageRow { to: "bob@example.com".into(), cc: "info@mine.com, carol@example.com".into(), ..msg() };
        assert_eq!(reply_draft(&m, &thread(), "me@mine.com", true, &aliases()).cc, "carol@example.com");
    }

    #[test]
    fn payload_to_seed_hands_the_composer_back_a_bare_from_address() {
        let seed = payload_to_seed(&ComposePayload {
            from: "Info Desk <info@mine.com>".into(),
            to: vec!["a@x.com".into()],
            subject: "s".into(),
            ..ComposePayload::default()
        });
        assert_eq!(seed.from.as_deref(), Some("info@mine.com"));
        assert_eq!(seed.to.as_deref(), Some("a@x.com"));
    }
}
