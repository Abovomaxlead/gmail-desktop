//! Per-account send-as alias cache. Stores the account's verified From
//! addresses in the existing key/value `settings` table under
//! `sendas:<accountId>` (the same pattern as the signature cache), so the
//! composer's From picker opens instantly and keeps working offline instead of
//! waiting on a Gmail round-trip.

use gn_core::send_as::SendAsAlias;
use serde_json::Value;

use crate::settings::{delete_kv_on, get_kv_on, set_kv_on};
use crate::{Result, Store};

fn cache_key(account_id: i64) -> String {
    format!("sendas:{account_id}")
}

// Narrow an untrusted parsed value to a SendAsAlias. The cache is our own JSON,
// but a shape change between app versions must degrade to "no cache" rather than
// hand the composer a half-typed alias.
fn as_alias(v: &Value) -> Option<SendAsAlias> {
    let o = v.as_object()?;
    let email = o.get("email")?.as_str().filter(|e| !e.is_empty())?;
    let text = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    let flag = |k: &str| o.get(k).and_then(Value::as_bool) == Some(true);
    Some(SendAsAlias {
        email: email.to_string(),
        display_name: text("displayName"),
        is_primary: flag("isPrimary"),
        is_default: flag("isDefault"),
        verified: flag("verified"),
        signature: text("signature"),
    })
}

impl Store {
    /// The cached alias list, or an empty list when nothing is cached yet.
    /// Never fails on bad data: a missing or corrupt row reads as "no aliases
    /// known", which the composer treats as "account address only".
    pub fn get_send_as_cache(&self, account_id: i64) -> Result<Vec<SendAsAlias>> {
        let Some(raw) = get_kv_on(&self.conn.lock(), &cache_key(account_id))? else {
            return Ok(Vec::new());
        };
        Ok(match serde_json::from_str::<Value>(&raw) {
            Ok(Value::Array(items)) => items.iter().filter_map(as_alias).collect(),
            _ => Vec::new(),
        })
    }

    pub fn set_send_as_cache(&self, account_id: i64, aliases: &[SendAsAlias]) -> Result<()> {
        set_kv_on(&self.conn.lock(), &cache_key(account_id), &serde_json::to_string(aliases)?)
    }

    /// Dropped together with the account so a re-added address never inherits
    /// stale aliases (`remove_account` deletes the account row itself).
    pub fn clear_send_as_cache(&self, account_id: i64) -> Result<()> {
        delete_kv_on(&self.conn.lock(), &cache_key(account_id))
    }
}

#[cfg(test)]
mod tests {
    use gn_core::send_as::SendAsAlias;

    use crate::testutil::store;

    fn alias(email: &str) -> SendAsAlias {
        SendAsAlias {
            email: email.into(),
            display_name: "Ada".into(),
            is_primary: true,
            is_default: false,
            verified: true,
            signature: "<p>sig</p>".into(),
        }
    }

    #[test]
    fn cache_round_trips_per_account_and_clears() {
        let s = store();
        assert!(s.get_send_as_cache(1).unwrap().is_empty());
        let list = vec![alias("a@x.com"), SendAsAlias { is_primary: false, ..alias("b@x.com") }];
        s.set_send_as_cache(1, &list).unwrap();
        assert_eq!(s.get_send_as_cache(1).unwrap(), list);
        assert!(s.get_send_as_cache(2).unwrap().is_empty());
        s.clear_send_as_cache(1).unwrap();
        assert!(s.get_send_as_cache(1).unwrap().is_empty());
    }

    #[test]
    fn a_corrupt_or_foreign_cache_reads_as_empty_and_bad_entries_are_dropped() {
        let s = store();
        let put = |v: &str| s.with_conn(|c| c.execute("INSERT OR REPLACE INTO settings (key, value) VALUES ('sendas:1', ?)", [v]).unwrap());
        put("{not json");
        assert!(s.get_send_as_cache(1).unwrap().is_empty());
        put(r#"{"email":"a@x.com"}"#); // not an array
        assert!(s.get_send_as_cache(1).unwrap().is_empty());
        put(r#"[{"email":"ok@x.com"},{"displayName":"no email"},{"email":""},42,{"email":"b@x.com","isPrimary":"yes","verified":true}]"#);
        let got = s.get_send_as_cache(1).unwrap();
        assert_eq!(got.iter().map(|a| a.email.as_str()).collect::<Vec<_>>(), ["ok@x.com", "b@x.com"]);
        assert_eq!(got[0], SendAsAlias {
            email: "ok@x.com".into(),
            display_name: String::new(),
            is_primary: false,
            is_default: false,
            verified: false,
            signature: String::new(),
        });
        assert!(!got[1].is_primary && got[1].verified); // only a real `true` counts
    }
}
