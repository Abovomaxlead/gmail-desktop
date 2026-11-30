//! Send-as alias model and the pure selection logic around it: which aliases
//! an account may actually send from (`sendable_aliases`), which one a new
//! compose opens with (`default_alias`), and which one a reply goes out from so
//! it leaves via the address the original mail arrived at (`alias_for_reply`).
//! Shared by the settings service and the composer's From picker.

use std::cmp::Ordering;
use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::address::email_of;

/// One row of Gmail's `users.settings.sendAs` list, reduced to what the app uses.
/// `signature` is read-only for every non-primary address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendAsAlias {
    pub email: String,
    pub display_name: String,
    pub is_primary: bool,
    pub is_default: bool,
    pub verified: bool,
    pub signature: String,
}

/// Case-insensitive address ordering standing in for `String.localeCompare`.
fn compare_email(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

/// The aliases the account may send from: verified only, primary first, the
/// rest alphabetical by address. The order is stable so the picker never
/// reshuffles between a cache read and a server refresh.
pub fn sendable_aliases(list: &[SendAsAlias]) -> Vec<SendAsAlias> {
    let mut out: Vec<SendAsAlias> = list.iter().filter(|a| a.verified).cloned().collect();
    out.sort_by(|a, b| {
        if a.is_primary != b.is_primary {
            return if a.is_primary { Ordering::Less } else { Ordering::Greater };
        }
        compare_email(&a.email, &b.email)
    });
    out
}

/// The From address a new compose opens with: Gmail's own default alias, else
/// the primary alias, else the account's own address. Only sendable aliases are
/// ever returned, so a revoked default can't leak into a new message.
pub fn default_alias(list: &[SendAsAlias], account_email: &str) -> String {
    let sendable = sendable_aliases(list);
    sendable
        .iter()
        .find(|a| a.is_default)
        .or_else(|| sendable.iter().find(|a| a.is_primary))
        .map_or_else(|| account_email.to_string(), |a| a.email.clone())
}

/// The From address for a reply: the alias the original message was addressed
/// to, so a mail that arrived at info@ is answered from info@ (Gmail's
/// behaviour). `recipients` is every address the original carried in
/// To/Cc/Delivered-To in any header form; falls back to [`default_alias`] when
/// none of them is a sendable alias.
pub fn alias_for_reply<S: AsRef<str>>(list: &[SendAsAlias], recipients: &[S], account_email: &str) -> String {
    let sendable = sendable_aliases(list);
    let seen: HashSet<String> = recipients.iter().map(|r| email_of(r.as_ref())).collect();
    match sendable.iter().find(|a| seen.contains(&a.email.to_lowercase())) {
        Some(hit) => hit.email.clone(),
        None => default_alias(list, account_email),
    }
}

/// The alias record for an address, if it is one we may send from. Used by the
/// composer to label the picker and by the send guard to validate a payload.
pub fn find_alias(list: &[SendAsAlias], email: &str) -> Option<SendAsAlias> {
    let wanted = email_of(email);
    sendable_aliases(list).into_iter().find(|a| a.email.to_lowercase() == wanted)
}

/// May this account send with this From address? The account's own address
/// always qualifies (it is the primary alias even when the cache is empty or
/// the token predates gmail.settings.basic); anything else must be a verified
/// alias. Gmail rejects a send from an unverified address, so this is checked
/// *before* enqueueing rather than letting the message sit in the outbox failing.
pub fn is_sendable_from(list: &[SendAsAlias], account_email: &str, from: &str) -> bool {
    let wanted = email_of(from);
    if wanted.is_empty() {
        return false;
    }
    if wanted == email_of(account_email) {
        return true;
    }
    find_alias(list, &wanted).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn primary() -> SendAsAlias {
        SendAsAlias { is_primary: true, display_name: "Me".into(), ..alias("me@corp.com") }
    }
    fn info() -> SendAsAlias {
        SendAsAlias { is_default: true, ..alias("info@corp.com") }
    }
    fn sales() -> SendAsAlias {
        alias("sales@corp.com")
    }
    fn pending() -> SendAsAlias {
        SendAsAlias { verified: false, ..alias("new@corp.com") }
    }

    fn emails(list: &[SendAsAlias]) -> Vec<&str> {
        list.iter().map(|a| a.email.as_str()).collect()
    }

    #[test]
    fn sendable_drops_unverified() {
        assert_eq!(emails(&sendable_aliases(&[primary(), pending()])), ["me@corp.com"]);
    }

    #[test]
    fn sendable_puts_primary_first_then_alphabetical() {
        assert_eq!(
            emails(&sendable_aliases(&[sales(), info(), primary()])),
            ["me@corp.com", "info@corp.com", "sales@corp.com"]
        );
    }

    #[test]
    fn sendable_does_not_mutate_input() {
        let list = [sales(), primary()];
        sendable_aliases(&list);
        assert_eq!(emails(&list), ["sales@corp.com", "me@corp.com"]);
    }

    #[test]
    fn sendable_is_empty_when_all_unverified() {
        assert!(sendable_aliases(&[pending()]).is_empty());
    }

    #[test]
    fn default_prefers_gmail_default_over_primary() {
        assert_eq!(default_alias(&[primary(), info()], "me@corp.com"), "info@corp.com");
    }

    #[test]
    fn default_falls_back_to_primary_then_account() {
        assert_eq!(default_alias(&[primary(), sales()], "me@corp.com"), "me@corp.com");
        assert_eq!(default_alias(&[], "me@corp.com"), "me@corp.com");
    }

    #[test]
    fn default_ignores_unverified_default() {
        let bad = SendAsAlias { is_default: true, verified: false, ..alias("nope@corp.com") };
        assert_eq!(default_alias(&[primary(), bad], "me@corp.com"), "me@corp.com");
    }

    #[test]
    fn reply_uses_alias_the_mail_was_addressed_to() {
        assert_eq!(alias_for_reply(&[primary(), sales()], &["sales@corp.com"], "me@corp.com"), "sales@corp.com");
    }

    #[test]
    fn reply_matches_display_name_form_and_case() {
        let l = [primary(), sales()];
        assert_eq!(alias_for_reply(&l, &["\"Sales Team\" <sales@corp.com>"], "me@corp.com"), "sales@corp.com");
        assert_eq!(alias_for_reply(&l, &["SALES@CORP.COM"], "me@corp.com"), "sales@corp.com");
    }

    #[test]
    fn reply_falls_back_to_default_alias() {
        assert_eq!(alias_for_reply(&[primary(), info()], &["someone@else.com"], "me@corp.com"), "info@corp.com");
    }

    #[test]
    fn reply_never_uses_unverified_alias() {
        assert_eq!(alias_for_reply(&[primary(), pending()], &["new@corp.com"], "me@corp.com"), "me@corp.com");
    }

    #[test]
    fn reply_prefers_primary_when_mail_went_to_several_aliases() {
        assert_eq!(
            alias_for_reply(&[sales(), primary()], &["sales@corp.com", "me@corp.com"], "me@corp.com"),
            "me@corp.com"
        );
    }

    #[test]
    fn find_alias_by_bare_and_header_form() {
        assert_eq!(find_alias(&[primary(), sales()], "sales@corp.com").unwrap().email, "sales@corp.com");
        assert_eq!(find_alias(&[primary()], "Me <me@corp.com>").unwrap().email, "me@corp.com");
    }

    #[test]
    fn find_alias_rejects_unknown_and_unverified() {
        assert!(find_alias(&[primary()], "stranger@corp.com").is_none());
        assert!(find_alias(&[primary(), pending()], "new@corp.com").is_none());
    }

    #[test]
    fn is_sendable_from_accepts_account_address_and_verified_aliases_only() {
        let l = [sales(), pending()];
        assert!(is_sendable_from(&l, "me@corp.com", "Me <ME@corp.com>"));
        assert!(is_sendable_from(&l, "me@corp.com", "sales@corp.com"));
        assert!(!is_sendable_from(&l, "me@corp.com", "new@corp.com"));
        assert!(!is_sendable_from(&l, "me@corp.com", ""));
    }
}
