//! Turns the search UI into query strings and back. `toggle_token`/`has_token`
//! back the quick-filter chips in the search dropdown (clicking a chip adds or
//! removes one operator), while `build_query`/`fields_from_query` are the two
//! directions of the advanced search-options panel: the panel opens pre-filled
//! from whatever is in the search box, and closes by writing a Gmail-style
//! query back into it. Both live off one syntax (`search::tokenize`).

use crate::search::tokenize;

/// Relative-age presets offered by the "Date within" select.
pub const DATE_WITHIN: [&str; 6] = ["1d", "3d", "7d", "1m", "6m", "1y"];

/// `in:` scopes offered by the "Search in" select.
pub const SEARCH_SCOPES: [&str; 4] = ["inbox", "anywhere", "spam", "trash"];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SearchFields {
    pub from: String,
    pub to: String,
    pub subject: String,
    /// Free-text terms that must be present.
    pub has_words: String,
    /// Free-text terms that must be absent (written back as `-term`).
    pub not_words: String,
    pub has_attachment: bool,
    pub unread: bool,
    pub starred: bool,
    /// One of [`DATE_WITHIN`], or empty.
    pub within: String,
    /// One of [`SEARCH_SCOPES`], or empty.
    pub scope: String,
}

pub fn is_empty_fields(f: &SearchFields) -> bool {
    build_query(f).is_empty()
}

/// Only quote when a value would otherwise tokenize into several terms.
fn quote(v: &str) -> String {
    if v.chars().any(char::is_whitespace) { format!("\"{}\"", v.replace('"', "")) } else { v.to_string() }
}

fn op(name: &str, value: &str, out: &mut Vec<String>) {
    let v = value.trim();
    if !v.is_empty() {
        out.push(format!("{name}:{}", quote(v)));
    }
}

pub fn build_query(f: &SearchFields) -> String {
    let mut parts: Vec<String> = Vec::new();
    op("from", &f.from, &mut parts);
    op("to", &f.to, &mut parts);
    op("subject", &f.subject, &mut parts);
    if f.has_attachment {
        parts.push("has:attachment".into());
    }
    if f.unread {
        parts.push("is:unread".into());
    }
    if f.starred {
        parts.push("is:starred".into());
    }
    if !f.within.is_empty() {
        parts.push(format!("newer_than:{}", f.within));
    }
    if !f.scope.is_empty() {
        parts.push(format!("in:{}", f.scope));
    }
    parts.extend(tokenize(f.has_words.trim()).into_iter().map(str::to_string));
    parts.extend(tokenize(f.not_words.trim()).into_iter().map(|t| if t.starts_with('-') { t.to_string() } else { format!("-{t}") }));
    parts.join(" ")
}

fn unquote(v: &str) -> &str {
    if v.starts_with('"') && v.ends_with('"') { v.get(1..v.len().saturating_sub(1)).unwrap_or("") } else { v }
}

/// Best-effort inverse of [`build_query`]. Operators the panel has a field for
/// land in that field; everything else (including operators only Gmail
/// understands) is preserved as free text so opening and closing the panel
/// never silently drops part of the user's query.
pub fn fields_from_query(query: &str) -> SearchFields {
    let mut f = SearchFields::default();
    let mut words: Vec<&str> = Vec::new();
    let mut not_words: Vec<&str> = Vec::new();

    for raw in tokenize(query.trim()) {
        let negated = raw.starts_with('-') && raw.len() > 1;
        let tok = if negated { &raw[1..] } else { raw };
        let colon = tok.find(':').filter(|&i| i > 0);
        let name = colon.map(|i| tok[..i].to_lowercase()).unwrap_or_default();
        let value = colon.map(|i| unquote(&tok[i + 1..])).unwrap_or_default();
        let value_lc = value.to_lowercase();

        if negated {
            not_words.push(unquote(tok));
            continue;
        }
        if name == "from" && f.from.is_empty() {
            f.from = value.to_string();
        } else if name == "to" && f.to.is_empty() {
            f.to = value.to_string();
        } else if name == "subject" && f.subject.is_empty() {
            f.subject = value.to_string();
        } else if name == "has" && value_lc == "attachment" {
            f.has_attachment = true;
        } else if name == "is" && value_lc == "unread" {
            f.unread = true;
        } else if name == "is" && value_lc == "starred" {
            f.starred = true;
        } else if name == "newer_than" && DATE_WITHIN.contains(&value_lc.as_str()) {
            f.within = value_lc;
        } else if name == "in" && SEARCH_SCOPES.contains(&value_lc.as_str()) {
            f.scope = value_lc;
        } else {
            words.push(raw);
        }
    }

    f.has_words = words.join(" ");
    f.not_words = not_words.join(" ");
    f
}

pub fn has_token(query: &str, token: &str) -> bool {
    let wanted = token.to_lowercase();
    tokenize(query.trim()).iter().any(|t| t.to_lowercase() == wanted)
}

/// Adds `token` to the query, or removes it when it is already there.
pub fn toggle_token(query: &str, token: &str) -> String {
    let wanted = token.to_lowercase();
    let mut kept: Vec<&str> = tokenize(query.trim()).into_iter().filter(|t| t.to_lowercase() != wanted).collect();
    if has_token(query, token) {
        return kept.join(" ");
    }
    kept.push(token);
    kept.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(f: impl FnOnce(&mut SearchFields)) -> SearchFields {
        let mut s = SearchFields::default();
        f(&mut s);
        s
    }

    #[test]
    fn toggling_a_chip_adds_it_then_removes_it_again() {
        let added = toggle_token("tom", "has:attachment");
        assert_eq!(added, "tom has:attachment");
        assert!(has_token(&added, "has:attachment"));
        assert_eq!(toggle_token(&added, "has:attachment"), "tom");
    }

    #[test]
    fn chip_toggling_is_case_insensitive_and_keeps_the_rest() {
        assert!(has_token("tom HAS:Attachment", "has:attachment"));
        assert_eq!(toggle_token("tom HAS:Attachment newer_than:7d", "has:attachment"), "tom newer_than:7d");
    }

    #[test]
    fn toggling_on_an_empty_box_yields_just_the_operator() {
        assert_eq!(toggle_token("", "from:me"), "from:me");
    }

    #[test]
    fn build_query_writes_operators_flags_and_excluded_words() {
        let q = build_query(&fields(|f| {
            f.from = "bob@x.com".into();
            f.subject = "q3 report".into();
            f.has_words = "budget final".into();
            f.not_words = "draft".into();
            f.has_attachment = true;
            f.unread = true;
            f.within = "7d".into();
            f.scope = "inbox".into();
        }));
        assert_eq!(q, "from:bob@x.com subject:\"q3 report\" has:attachment is:unread newer_than:7d in:inbox budget final -draft");
    }

    #[test]
    fn build_query_is_empty_when_nothing_is_filled_in() {
        assert_eq!(build_query(&SearchFields::default()), "");
        assert!(is_empty_fields(&SearchFields::default()));
    }

    #[test]
    fn already_negated_excluded_words_are_not_double_negated() {
        assert_eq!(build_query(&fields(|f| f.not_words = "-draft old".into())), "-draft -old");
    }

    #[test]
    fn fields_from_query_reads_a_query_back_into_the_panel() {
        assert_eq!(
            fields_from_query("from:bob@x.com subject:\"q3 report\" has:attachment newer_than:7d in:trash hello -draft"),
            fields(|f| {
                f.from = "bob@x.com".into();
                f.subject = "q3 report".into();
                f.has_attachment = true;
                f.within = "7d".into();
                f.scope = "trash".into();
                f.has_words = "hello".into();
                f.not_words = "draft".into();
            })
        );
    }

    #[test]
    fn operators_without_a_field_survive_as_free_text() {
        let f = fields_from_query("label:Clients filename:report.pdf tom");
        assert_eq!(f.has_words, "label:Clients filename:report.pdf tom");
        assert_eq!(build_query(&f), "label:Clients filename:report.pdf tom");
    }

    #[test]
    fn unsupported_relative_age_stays_free_text() {
        let f = fields_from_query("newer_than:2w");
        assert_eq!(f.within, "");
        assert_eq!(f.has_words, "newer_than:2w");
    }

    #[test]
    fn round_trip_through_the_panel_preserves_the_query() {
        let query = "from:me is:starred newer_than:1m in:anywhere invoice -reminder";
        assert_eq!(build_query(&fields_from_query(query)), query);
    }
}
