//! UI string catalogue: the English and Dutch tables (`i18n_en.rs`, `i18n_nl.rs`, ported 1:1 from
//! `src/renderer/src/i18n/{en,nl}.ts`) plus the runtime lookup. The active language is a process-wide
//! setting switched from `Settings.app_language`; a key missing from the active table falls back to
//! English, and a key missing everywhere returns the key itself. `{name}` placeholders are filled by
//! [`t_args`].

use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};

use gn_core::settings::AppLanguage;

use crate::i18n_en::EN;
use crate::i18n_nl::NL;

static CURRENT: AtomicU8 = AtomicU8::new(0);

fn index(table: &'static [(&'static str, &'static str)]) -> HashMap<&'static str, &'static str> {
    table.iter().copied().collect()
}

static EN_MAP: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| index(EN));
static NL_MAP: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| index(NL));

pub fn set_language(language: AppLanguage) {
    CURRENT.store(
        match language {
            AppLanguage::En => 0,
            AppLanguage::Nl => 1,
        },
        Ordering::Relaxed,
    );
}

pub fn language() -> AppLanguage {
    if CURRENT.load(Ordering::Relaxed) == 1 { AppLanguage::Nl } else { AppLanguage::En }
}

fn lookup(lang: AppLanguage, key: &str) -> Option<&'static str> {
    let primary = match lang {
        AppLanguage::En => &*EN_MAP,
        AppLanguage::Nl => &*NL_MAP,
    };
    primary.get(key).or_else(|| EN_MAP.get(key)).copied()
}

/// Resolves `key` in the active language.
pub fn t(key: &str) -> String {
    lookup(language(), key).map_or_else(|| key.to_string(), str::to_string)
}

/// Resolves `key` and fills `{name}` placeholders from `vars`; unknown placeholders stay as written.
pub fn t_args(key: &str, vars: &[(&str, &str)]) -> String {
    match lookup(language(), key) {
        Some(template) => gn_core::translate::interpolate(template, vars),
        None => key.to_string(),
    }
}

/// The translator in the shape pure helpers in `gn_core` expect.
pub fn translate(key: &str, vars: &[(&str, &str)]) -> String {
    t_args(key, vars)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn english_and_dutch_have_identical_key_sets() {
        let en: BTreeSet<_> = EN.iter().map(|(k, _)| *k).collect();
        let nl: BTreeSet<_> = NL.iter().map(|(k, _)| *k).collect();
        assert_eq!(en.len(), EN.len(), "duplicate keys in en table");
        assert_eq!(nl.len(), NL.len(), "duplicate keys in nl table");
        let only_en: Vec<_> = en.difference(&nl).collect();
        let only_nl: Vec<_> = nl.difference(&en).collect();
        assert!(only_en.is_empty(), "keys missing from nl: {only_en:?}");
        assert!(only_nl.is_empty(), "keys missing from en: {only_nl:?}");
        assert!(en.len() > 600);
    }

    #[test]
    fn placeholders_match_between_languages() {
        let re = regex::Regex::new(r"\{(\w+)\}").unwrap();
        let names = |s: &str| -> BTreeSet<String> { re.captures_iter(s).map(|c| c[1].to_string()).collect() };
        for ((key, en), (_, nl)) in EN.iter().zip(NL.iter()) {
            assert_eq!(names(en), names(nl), "placeholder mismatch for {key}");
        }
    }

    #[test]
    fn interpolates_and_falls_back() {
        set_language(AppLanguage::En);
        assert_eq!(t_args("account.unread", &[("count", "3")]), "3 unread");
        assert_eq!(t("no.such.key"), "no.such.key");
        assert_eq!(t_args("list.pageRange", &[("start", "1"), ("end", "50"), ("total", "234")]), "1–50 of 234");
        // Dutch is checked through `lookup` so the process-wide language stays English for parallel tests.
        assert_eq!(lookup(AppLanguage::Nl, "common.cancel"), Some("Annuleren"));
        assert_eq!(lookup(AppLanguage::Nl, "shell.noAccounts"), Some("Welkom bij Gmail Native"));
    }
}
