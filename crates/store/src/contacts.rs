//! Derives contact/address-autocomplete suggestions from locally synced mail
//! headers (no separate contacts table). Aggregates unique From/To/Cc
//! addresses per account, then filters and ranks them for a compose query
//! (same-domain boost, frequency, recency, then alphabetical) via
//! `suggest_contacts` / `aggregate_contacts` / `rank_suggestions`.

use std::cmp::Reverse;
use std::collections::HashMap;

use gn_core::address_list::parse_address_list;
use gn_core::types::ContactSuggestion;

use crate::accounts::account_email_on;
use crate::{Result, Store};

/// Default number of suggestions.
pub const DEFAULT_SUGGESTION_LIMIT: usize = 8;

// Public webmail providers where "same domain as my account" carries no
// organizational signal — a gmail.com account shouldn't boost every other
// gmail.com address to the top.
const PUBLIC_PROVIDERS: [&str; 6] =
    ["gmail.com", "googlemail.com", "outlook.com", "hotmail.com", "live.com", "yahoo.com"];

fn domain_of(email: &str) -> String {
    email.rfind('@').map_or_else(String::new, |at| email[at + 1..].to_lowercase())
}

struct Acc {
    email: String,
    count: u32,
    last_used_at: i64,
    /// Display names in first-seen order with their occurrence counts.
    names: Vec<(String, u32)>,
}

/// Aggregates the already-loaded `(from, to, cc, date)` header rows into one
/// entry per unique (lowercased) email, excluding `account_email`.
fn aggregate(rows: &[(String, String, String, i64)], account_email: &str) -> Vec<ContactSuggestion> {
    let own = account_email.to_lowercase();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut accs: Vec<Acc> = Vec::new();

    for (from, to, cc, date) in rows {
        for header in [from, to, cc] {
            for parsed in parse_address_list(header) {
                let email = parsed.email.to_lowercase();
                if email == own {
                    continue;
                }
                let i = *index.entry(email.clone()).or_insert_with(|| {
                    accs.push(Acc { email, count: 0, last_used_at: 0, names: Vec::new() });
                    accs.len() - 1
                });
                let acc = &mut accs[i];
                acc.count += 1;
                acc.last_used_at = acc.last_used_at.max(*date);
                if let Some(name) = parsed.name {
                    match acc.names.iter_mut().find(|(n, _)| *n == name) {
                        Some((_, n)) => *n += 1,
                        None => acc.names.push((name, 1)),
                    }
                }
            }
        }
    }

    accs.into_iter()
        .map(|acc| {
            // Strictly-greater keeps the first-seen name on a tie.
            let mut best: Option<&(String, u32)> = None;
            for entry in &acc.names {
                if best.is_none_or(|b| entry.1 > b.1) {
                    best = Some(entry);
                }
            }
            // Mail headers carry no photos — photo_url starts None and is only ever
            // filled in later by the UI, by matching this row against a directory
            // hit for the same address.
            ContactSuggestion {
                email: acc.email,
                name: best.map(|(n, _)| n.clone()),
                count: acc.count,
                last_used_at: acc.last_used_at,
                photo_url: None,
            }
        })
        .collect()
}

fn matches_query(c: &ContactSuggestion, q: &str) -> bool {
    if q.is_empty() || c.email.to_lowercase().starts_with(q) {
        return true;
    }
    c.name.as_ref().is_some_and(|n| n.to_lowercase().split_whitespace().any(|w| w.starts_with(q)))
}

/// Pure filter + rank over an already-aggregated contact list. Ranking:
/// same-domain-as-account boost first (skipped for public-provider account
/// domains), then count desc, then last-used desc, then email asc for a
/// stable order.
pub fn rank_suggestions(
    contacts: &[ContactSuggestion],
    account_email: &str,
    query: &str,
    limit: usize,
) -> Vec<ContactSuggestion> {
    let q = query.trim().to_lowercase();
    let account_domain = domain_of(account_email);
    let boost_domain =
        if account_domain.is_empty() || PUBLIC_PROVIDERS.contains(&account_domain.as_str()) { String::new() } else { account_domain };
    let boosted = |c: &ContactSuggestion| !boost_domain.is_empty() && domain_of(&c.email) == boost_domain;

    let mut hits: Vec<&ContactSuggestion> = contacts.iter().filter(|c| matches_query(c, &q)).collect();
    hits.sort_by(|a, b| {
        Reverse(boosted(a))
            .cmp(&Reverse(boosted(b)))
            .then(Reverse(a.count).cmp(&Reverse(b.count)))
            .then(Reverse(a.last_used_at).cmp(&Reverse(b.last_used_at)))
            .then_with(|| a.email.cmp(&b.email))
    });
    hits.into_iter().take(limit).cloned().collect()
}

impl Store {
    /// The lowercased email of an account (`""` if unknown).
    pub fn account_email_by_id(&self, account_id: i64) -> Result<String> {
        account_email_on(&self.conn.lock(), account_id)
    }

    /// Full aggregate over the account's synced mail headers → one entry per
    /// unique (lowercased) email, excluding the account's own address. This is
    /// the expensive DB scan; callers cache its result so keystrokes only
    /// re-rank ([`rank_suggestions`]), never re-scan.
    pub fn aggregate_contacts(&self, account_id: i64, account_email: &str) -> Result<Vec<ContactSuggestion>> {
        let rows = {
            let conn = self.conn.lock();
            let mut stmt = conn.prepare("SELECT from_addr, to_addrs, cc_addrs, date FROM messages WHERE account_id = ?")?;
            stmt.query_map([account_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        Ok(aggregate(&rows, account_email))
    }

    pub fn suggest_contacts(&self, account_id: i64, query: &str, limit: usize) -> Result<Vec<ContactSuggestion>> {
        let email = self.account_email_by_id(account_id)?;
        Ok(rank_suggestions(&self.aggregate_contacts(account_id, &email)?, &email, query, limit))
    }
}

#[cfg(test)]
mod tests {
    use gn_core::types::MessageRow;

    use super::DEFAULT_SUGGESTION_LIMIT;
    use crate::Store;
    use crate::testutil::store;
    use crate::threads::fixtures::message;

    fn msg(id: &str, from: &str, to: &str, cc: &str, date: i64) -> MessageRow {
        MessageRow { from: from.into(), to: to.into(), cc: cc.into(), date, ..message(id, "t", &[]) }
    }

    fn setup(email: &str) -> (Store, i64) {
        let s = store();
        let a = s.upsert_account(email, b"rt").unwrap().id;
        (s, a)
    }

    fn emails(s: &Store, a: i64, q: &str) -> Vec<String> {
        s.suggest_contacts(a, q, DEFAULT_SUGGESTION_LIMIT).unwrap().into_iter().map(|c| c.email).collect()
    }

    #[test]
    fn aggregates_unique_emails_across_from_to_cc_with_count_and_last_used_at() {
        let (s, a) = setup("me@corp.com");
        s.upsert_messages(
            a,
            &[
                msg("m1", "Ann Smith <ann@corp.com>", "me@corp.com", "", 1000),
                msg("m2", "me@corp.com", "Ann Smith <ann@corp.com>, Bob <bob@corp.com>", "", 3000),
                msg("m3", "ann@corp.com", "", "Bob <bob@corp.com>", 2000),
            ],
        )
        .unwrap();
        let rows = s.suggest_contacts(a, "a", 8).unwrap();
        let ann = rows.iter().find(|r| r.email == "ann@corp.com").unwrap();
        assert_eq!(ann.name.as_deref(), Some("Ann Smith"));
        assert_eq!(ann.count, 3); // m1 from, m2 to, m3 from
        assert_eq!(ann.last_used_at, 3000);
    }

    #[test]
    fn always_produces_a_none_photo_url() {
        let (s, a) = setup("me@corp.com");
        s.upsert_messages(a, &[msg("m1", "Ann Smith <ann@corp.com>", "me@corp.com", "", 1000)]).unwrap();
        assert_eq!(s.suggest_contacts(a, "a", 8).unwrap()[0].photo_url, None);
    }

    #[test]
    fn excludes_the_account_own_address() {
        let (s, a) = setup("me@corp.com");
        s.upsert_messages(a, &[msg("m1", "me@corp.com", "ann@corp.com", "", 1000)]).unwrap();
        let e = emails(&s, a, "");
        assert!(e.contains(&"ann@corp.com".to_string()));
        assert!(!e.contains(&"me@corp.com".to_string()));
    }

    #[test]
    fn prefix_match_is_case_insensitive_on_email_or_any_name_word() {
        let (s, a) = setup("me@corp.com");
        s.upsert_messages(
            a,
            &[
                msg("m1", "Jane Wilson <jane@corp.com>", "me@corp.com", "", 1000),
                msg("m2", "Karl Brown <karl@other.com>", "me@corp.com", "", 1000),
            ],
        )
        .unwrap();
        assert_eq!(emails(&s, a, "wil"), ["jane@corp.com"]); // by name word "Wilson"
        assert_eq!(emails(&s, a, "KAR"), ["karl@other.com"]); // by email prefix
        assert!(emails(&s, a, "zzz").is_empty());
    }

    #[test]
    fn most_frequent_non_null_name_wins() {
        let (s, a) = setup("me@corp.com");
        s.upsert_messages(
            a,
            &[
                msg("m1", "Robert <rob@corp.com>", "me@corp.com", "", 1000),
                msg("m2", "Bob <rob@corp.com>", "me@corp.com", "", 1000),
                msg("m3", "Bob <rob@corp.com>", "me@corp.com", "", 1000),
                msg("m4", "rob@corp.com", "me@corp.com", "", 1000), // bare, ignored for name
            ],
        )
        .unwrap();
        assert_eq!(s.suggest_contacts(a, "rob", 8).unwrap()[0].name.as_deref(), Some("Bob"));
    }

    #[test]
    fn same_domain_boost_ranks_org_contacts_above_higher_external_counts() {
        let (s, a) = setup("me@corp.com");
        s.upsert_messages(
            a,
            &[
                msg("m1", "Ext One <ext@gmail.com>", "me@corp.com", "", 5000),
                msg("m2", "Ext One <ext@gmail.com>", "me@corp.com", "", 5000),
                msg("m3", "Ext One <ext@gmail.com>", "me@corp.com", "", 5000),
                msg("m4", "Org Guy <org@corp.com>", "me@corp.com", "", 1000),
            ],
        )
        .unwrap();
        assert_eq!(emails(&s, a, "o")[0], "org@corp.com"); // domain boost wins over count
    }

    #[test]
    fn domain_boost_is_skipped_for_public_provider_account_domains() {
        let (s, a) = setup("me@gmail.com");
        s.upsert_messages(
            a,
            &[
                msg("m1", "Pop One <pop@gmail.com>", "me@gmail.com", "", 1000),
                msg("m2", "Big Corp <corp@corp.com>", "me@gmail.com", "", 5000),
                msg("m3", "Big Corp <corp@corp.com>", "me@gmail.com", "", 5000),
            ],
        )
        .unwrap();
        assert_eq!(emails(&s, a, ""), ["corp@corp.com", "pop@gmail.com"]); // pure count desc
    }

    #[test]
    fn ties_break_by_count_desc_then_last_used_desc_then_email() {
        let (s, a) = setup("me@corp.com");
        s.upsert_messages(
            a,
            &[
                msg("m1", "A <a@ext.com>", "me@corp.com", "", 1000),
                msg("m2", "A <a@ext.com>", "me@corp.com", "", 2000),
                msg("m3", "B <b@ext.com>", "me@corp.com", "", 9000),
                msg("m4", "C <c@ext.com>", "me@corp.com", "", 9000),
            ],
        )
        .unwrap();
        assert_eq!(emails(&s, a, ""), ["a@ext.com", "b@ext.com", "c@ext.com"]);
    }

    #[test]
    fn respects_the_limit() {
        let (s, a) = setup("me@corp.com");
        let msgs: Vec<_> = (0..20).map(|i| msg(&format!("m{i}"), &format!("p{i} <p{i}@ext.com>"), "me@corp.com", "", 1)).collect();
        s.upsert_messages(a, &msgs).unwrap();
        assert_eq!(s.suggest_contacts(a, "p", 5).unwrap().len(), 5);
        assert_eq!(s.suggest_contacts(a, "p", DEFAULT_SUGGESTION_LIMIT).unwrap().len(), 8);
    }

    #[test]
    fn scoped_to_the_account() {
        let (s, a) = setup("me@corp.com");
        let b = s.upsert_account("other@corp.com", b"rt").unwrap().id;
        s.upsert_messages(a, &[msg("m1", "Only A <onlya@corp.com>", "me@corp.com", "", 1)]).unwrap();
        assert!(s.suggest_contacts(b, "only", 8).unwrap().is_empty());
    }
}
