//! Recipient-autocomplete merge logic. Combines local mail-history contact
//! suggestions with org-directory lookup results into one ranked, deduped list
//! for the composer's To/Cc/Bcc dropdown, enriching local contacts with a
//! directory photo when available.

use std::collections::{HashMap, HashSet};

use crate::types::{ContactSuggestion, DirectoryPerson};

fn has_photo(url: &Option<String>) -> bool {
    url.as_deref().is_some_and(|u| !u.is_empty())
}

/// Merges the two recipient-autocomplete sources for display: local mail
/// history first (ranking untouched — someone the user actually mails always
/// outranks a directory hit), then directory-only results in API order.
/// Dedupe is case-insensitive by email with local winning; directory emails are
/// lowercased to match the local store's convention. Output stays bounded by
/// the inputs, so no extra cap is applied here.
///
/// Photos: appended (directory-only) rows carry the directory hit's photo
/// straight through. On a dedupe match, the local row (which wins) is ENRICHED
/// with the directory hit's photo when the local row has none yet — the
/// zero-extra-API-calls path. A local row that already has a photo is left alone.
pub fn merge_suggestions(local: &[ContactSuggestion], directory: &[DirectoryPerson]) -> Vec<ContactSuggestion> {
    let mut seen: HashSet<String> = local.iter().map(|c| c.email.to_lowercase()).collect();
    // First directory photo per email wins, matching the "duplicate directory
    // entries collapse to the first" rule for appended rows.
    let mut photo_by_email: HashMap<String, &str> = HashMap::new();
    for p in directory {
        if let Some(url) = p.photo_url.as_deref().filter(|u| !u.is_empty()) {
            photo_by_email.entry(p.email.to_lowercase()).or_insert(url);
        }
    }

    let mut merged: Vec<ContactSuggestion> = local
        .iter()
        .map(|c| {
            let mut c = c.clone();
            if !has_photo(&c.photo_url)
                && let Some(url) = photo_by_email.get(&c.email.to_lowercase())
            {
                c.photo_url = Some((*url).to_string());
            }
            c
        })
        .collect();
    for p in directory {
        let email = p.email.to_lowercase();
        if !seen.insert(email.clone()) {
            continue;
        }
        merged.push(ContactSuggestion {
            email,
            name: p.name.clone(),
            count: 0,
            last_used_at: 0,
            photo_url: p.photo_url.clone(),
        });
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(email: &str, name: Option<&str>, count: u32, photo: Option<&str>) -> ContactSuggestion {
        ContactSuggestion {
            email: email.into(),
            name: name.map(Into::into),
            count,
            last_used_at: 1000,
            photo_url: photo.map(Into::into),
        }
    }

    fn dir(email: &str, name: Option<&str>, photo: Option<&str>) -> DirectoryPerson {
        DirectoryPerson { email: email.into(), name: name.map(Into::into), photo_url: photo.map(Into::into) }
    }

    fn from_dir(email: &str, name: Option<&str>, photo: Option<&str>) -> ContactSuggestion {
        ContactSuggestion {
            email: email.into(),
            name: name.map(Into::into),
            count: 0,
            last_used_at: 0,
            photo_url: photo.map(Into::into),
        }
    }

    fn emails(v: &[ContactSuggestion]) -> Vec<&str> {
        v.iter().map(|s| s.email.as_str()).collect()
    }

    #[test]
    fn empty_inputs_merge_to_empty() {
        assert!(merge_suggestions(&[], &[]).is_empty());
    }

    #[test]
    fn local_only_passes_through_untouched() {
        let l = [local("a@corp.com", Some("Ann"), 3, None), local("b@corp.com", Some("Bob"), 1, None)];
        assert_eq!(merge_suggestions(&l, &[]), l);
    }

    #[test]
    fn directory_only_entries_become_zero_usage_suggestions() {
        assert_eq!(merge_suggestions(&[], &[dir("c@corp.com", Some("Cee"), None)]), [from_dir("c@corp.com", Some("Cee"), None)]);
    }

    #[test]
    fn every_local_row_precedes_every_directory_only_row() {
        let merged = merge_suggestions(&[local("z@corp.com", Some("Zed"), 1, None)], &[dir("a@corp.com", Some("Ann"), None)]);
        assert_eq!(emails(&merged), ["z@corp.com", "a@corp.com"]);
    }

    #[test]
    fn dedupe_is_case_insensitive_and_local_wins() {
        let l = local("ann@corp.com", Some("Ann History"), 5, None);
        assert_eq!(merge_suggestions(std::slice::from_ref(&l), &[dir("Ann@Corp.com", Some("Ann Directory"), None)]), [l]);
    }

    #[test]
    fn directory_emails_are_lowercased() {
        assert_eq!(merge_suggestions(&[], &[dir("Bob@Corp.com", Some("Bob"), None)]), [from_dir("bob@corp.com", Some("Bob"), None)]);
    }

    #[test]
    fn duplicate_directory_entries_collapse_to_the_first() {
        let merged = merge_suggestions(&[], &[dir("a@corp.com", Some("Ann"), None), dir("A@CORP.com", Some("Ann Alias"), None)]);
        assert_eq!(merged, [from_dir("a@corp.com", Some("Ann"), None)]);
    }

    #[test]
    fn relative_order_within_each_source_is_preserved() {
        let merged = merge_suggestions(
            &[local("l1@x.com", None, 1, None), local("l2@x.com", None, 1, None)],
            &[dir("d1@x.com", None, None), dir("d2@x.com", None, None)],
        );
        assert_eq!(emails(&merged), ["l1@x.com", "l2@x.com", "d1@x.com", "d2@x.com"]);
    }

    #[test]
    fn directory_photo_is_carried_onto_appended_rows() {
        let url = "https://lh3.googleusercontent.com/a/c";
        assert_eq!(merge_suggestions(&[], &[dir("c@corp.com", Some("Cee"), Some(url))]), [from_dir("c@corp.com", Some("Cee"), Some(url))]);
    }

    #[test]
    fn local_row_is_enriched_with_the_directory_photo_on_a_dedupe_match() {
        let url = "https://lh3.googleusercontent.com/a/ann";
        let merged = merge_suggestions(
            &[local("ann@corp.com", Some("Ann History"), 5, None)],
            &[dir("Ann@Corp.com", Some("Ann Directory"), Some(url))],
        );
        assert_eq!(merged, [local("ann@corp.com", Some("Ann History"), 5, Some(url))]);
    }

    #[test]
    fn local_row_without_a_directory_match_keeps_its_none_photo() {
        let merged = merge_suggestions(&[local("z@corp.com", Some("Zed"), 1, None)], &[dir("a@corp.com", Some("Ann"), Some("https://x/a"))]);
        assert_eq!(merged[0].photo_url, None);
    }

    #[test]
    fn existing_local_photo_is_not_overwritten() {
        let merged = merge_suggestions(
            &[local("ann@corp.com", Some("Ann History"), 5, Some("https://existing/ann"))],
            &[dir("ann@corp.com", Some("Ann Directory"), None)],
        );
        assert_eq!(merged[0].photo_url.as_deref(), Some("https://existing/ann"));
    }
}
