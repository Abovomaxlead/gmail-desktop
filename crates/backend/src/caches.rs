//! In-memory caches the IPC layer kept in module-level maps:
//!
//! * recipient autocomplete: the full contact aggregate over an account's synced
//!   mail headers is expensive, so it is built once per account and reused across
//!   keystrokes (only re-ranked, never re-scanned). A `threads` broadcast marks it
//!   stale, but no more than once per 60 s so heavy sync bursts can't thrash it.
//! * directory autocomplete: per-account query -> result map, 60 s TTL, LRU capped
//!   at 50 entries, since every miss is a network call; failures log once per
//!   account per session (directory trouble must stay invisible while composing).
//! * avatar photos: per-account URL -> image map, LRU capped at 100 entries. A
//!   cached `None` (fetch failed or disallowed) is kept too — no point re-fetching
//!   a broken URL on every keystroke.
//!
//! Directory and avatar caches are evicted together when an account is removed
//! or reconnected (the fresh token may change what is allowed).

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use gn_core::types::{AvatarImage, ContactSuggestion, DirectoryPerson};
use parking_lot::Mutex;

pub(crate) const CONTACT_INVALIDATE_MIN_GAP_MS: i64 = 60_000;
pub(crate) const DIRECTORY_TTL_MS: i64 = 60_000;
pub(crate) const DIRECTORY_CACHE_MAX: usize = 50;
pub(crate) const AVATAR_CACHE_MAX: usize = 100;

/// A tiny LRU map: hits move to the back, inserts evict the front beyond `cap`.
/// Linear scans are fine at these capacities.
pub(crate) struct Lru<V> {
    cap: usize,
    items: Vec<(String, V)>,
}

impl<V: Clone> Lru<V> {
    pub fn new(cap: usize) -> Self {
        Self { cap, items: Vec::new() }
    }

    /// The value for `key`, refreshing its recency.
    pub fn get(&mut self, key: &str) -> Option<V> {
        let pos = self.items.iter().position(|(k, _)| k == key)?;
        let entry = self.items.remove(pos);
        let value = entry.1.clone();
        self.items.push(entry);
        Some(value)
    }

    pub fn insert(&mut self, key: &str, value: V) {
        self.items.retain(|(k, _)| k != key);
        self.items.push((key.to_owned(), value));
        if self.items.len() > self.cap {
            self.items.remove(0);
        }
    }

    #[cfg(test)]
    pub fn keys(&self) -> Vec<&str> {
        self.items.iter().map(|(k, _)| k.as_str()).collect()
    }
}

pub(crate) struct ContactEntry {
    pub email: String,
    pub contacts: Vec<ContactSuggestion>,
}

#[derive(Clone)]
pub(crate) struct DirectoryEntry {
    pub at: i64,
    pub people: Vec<DirectoryPerson>,
}

#[derive(Default)]
pub(crate) struct Caches {
    contacts: Mutex<HashMap<i64, ContactEntry>>,
    contacts_invalidated_at: Mutex<HashMap<i64, i64>>,
    directory: Mutex<HashMap<i64, Lru<DirectoryEntry>>>,
    directory_logged: Mutex<HashSet<i64>>,
    avatars: Mutex<HashMap<i64, Lru<Option<AvatarImage>>>>,
}

impl Caches {
    /// Marks the account's contact aggregate stale, at most once per minute.
    pub fn invalidate_contacts(&self, account_id: i64, now_ms: i64) {
        let mut at = self.contacts_invalidated_at.lock();
        if now_ms - at.get(&account_id).copied().unwrap_or(0) < CONTACT_INVALIDATE_MIN_GAP_MS {
            return;
        }
        at.insert(account_id, now_ms);
        self.contacts.lock().remove(&account_id);
    }

    /// Runs `f` on the account's contact aggregate, building it with `build` first
    /// when absent.
    pub fn with_contacts<T>(
        &self,
        account_id: i64,
        build: impl FnOnce() -> anyhow::Result<ContactEntry>,
        f: impl FnOnce(&ContactEntry) -> T,
    ) -> anyhow::Result<T> {
        let mut map = self.contacts.lock();
        if let Entry::Vacant(slot) = map.entry(account_id) {
            slot.insert(build()?);
        }
        Ok(f(&map[&account_id]))
    }

    pub fn directory_get(&self, account_id: i64, query: &str, now_ms: i64) -> Option<Vec<DirectoryPerson>> {
        let mut map = self.directory.lock();
        let hit = map.get_mut(&account_id)?.get(query)?;
        (now_ms - hit.at < DIRECTORY_TTL_MS).then_some(hit.people)
    }

    pub fn directory_put(&self, account_id: i64, query: &str, people: Vec<DirectoryPerson>, now_ms: i64) {
        self.directory
            .lock()
            .entry(account_id)
            .or_insert_with(|| Lru::new(DIRECTORY_CACHE_MAX))
            .insert(query, DirectoryEntry { at: now_ms, people });
    }

    /// `true` the first time it is called for the account in this session.
    pub fn first_directory_failure(&self, account_id: i64) -> bool {
        self.directory_logged.lock().insert(account_id)
    }

    /// `Some(cached)` when the URL was fetched before (the cached value may itself be `None`).
    pub fn avatar_get(&self, account_id: i64, url: &str) -> Option<Option<AvatarImage>> {
        self.avatars.lock().get_mut(&account_id)?.get(url)
    }

    pub fn avatar_put(&self, account_id: i64, url: &str, image: Option<AvatarImage>) {
        self.avatars.lock().entry(account_id).or_insert_with(|| Lru::new(AVATAR_CACHE_MAX)).insert(url, image);
    }

    /// Drops the account's directory + avatar caches (account removed / reconnected).
    pub fn evict_account(&self, account_id: i64) {
        self.directory.lock().remove(&account_id);
        self.directory_logged.lock().remove(&account_id);
        self.avatars.lock().remove(&account_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(email: &str) -> DirectoryPerson {
        DirectoryPerson { name: None, email: email.into(), photo_url: None }
    }

    #[test]
    fn lru_evicts_the_least_recently_used_entry() {
        let mut lru = Lru::new(2);
        lru.insert("a", 1);
        lru.insert("b", 2);
        assert_eq!(lru.get("a"), Some(1)); // refresh a
        lru.insert("c", 3); // evicts b
        assert_eq!(lru.keys(), ["a", "c"]);
        assert_eq!(lru.get("b"), None);
    }

    #[test]
    fn directory_entries_expire_after_the_ttl() {
        let c = Caches::default();
        c.directory_put(1, "ann", vec![person("a@x.com")], 1_000);
        assert!(c.directory_get(1, "ann", 1_000 + DIRECTORY_TTL_MS - 1).is_some());
        assert!(c.directory_get(1, "ann", 1_000 + DIRECTORY_TTL_MS).is_none());
        assert!(c.directory_get(2, "ann", 1_000).is_none()); // per account
    }

    #[test]
    fn the_directory_cache_is_capped_at_fifty_queries() {
        let c = Caches::default();
        for i in 0..=DIRECTORY_CACHE_MAX {
            c.directory_put(1, &format!("q{i}"), vec![], 0);
        }
        assert!(c.directory_get(1, "q0", 0).is_none());
        assert!(c.directory_get(1, &format!("q{DIRECTORY_CACHE_MAX}"), 0).is_some());
    }

    #[test]
    fn a_failure_is_logged_once_per_account_until_evicted() {
        let c = Caches::default();
        assert!(c.first_directory_failure(1));
        assert!(!c.first_directory_failure(1));
        assert!(c.first_directory_failure(2));
        c.evict_account(1);
        assert!(c.first_directory_failure(1));
    }

    #[test]
    fn a_cached_none_avatar_is_remembered_and_eviction_clears_it() {
        let c = Caches::default();
        assert_eq!(c.avatar_get(1, "u"), None);
        c.avatar_put(1, "u", None);
        assert_eq!(c.avatar_get(1, "u"), Some(None));
        c.evict_account(1);
        assert_eq!(c.avatar_get(1, "u"), None);
    }

    #[test]
    fn contact_invalidation_is_rate_limited_to_once_a_minute() {
        let c = Caches::default();
        let build = || Ok(ContactEntry { email: "a@x.com".into(), contacts: vec![] });
        c.with_contacts(1, build, |_| ()).unwrap();
        c.invalidate_contacts(1, 1_000_000); // first invalidation goes through
        let mut rebuilt = 0;
        c.with_contacts(1, || { rebuilt += 1; build() }, |_| ()).unwrap();
        assert_eq!(rebuilt, 1);
        c.invalidate_contacts(1, 1_000_000 + CONTACT_INVALIDATE_MIN_GAP_MS - 1); // too soon: kept
        c.with_contacts(1, || { rebuilt += 1; build() }, |_| ()).unwrap();
        assert_eq!(rebuilt, 1);
        c.invalidate_contacts(1, 1_000_000 + CONTACT_INVALIDATE_MIN_GAP_MS);
        c.with_contacts(1, || { rebuilt += 1; build() }, |_| ()).unwrap();
        assert_eq!(rebuilt, 2);
    }
}
