//! The translator seam between pure logic and the UI's i18n catalog: a
//! `Translate` callback type, `{name}` placeholder interpolation, and
//! `I18nText` (an i18n key with variables, or a literal that must never be
//! translated, e.g. a user label name).

/// Looks up `key` in the active catalog and interpolates `vars`
/// (`{name}` placeholders). Mirrors the TS `TFunction` threaded through
/// the renderer helpers.
pub type Translate<'a> = &'a dyn Fn(&str, &[(&str, &str)]) -> String;

/// Replaces every `{name}` in `template` with the matching variable; unknown
/// placeholders are left untouched.
pub fn interpolate(template: &str, vars: &[(&str, &str)]) -> String {
    if vars.is_empty() || !template.contains('{') {
        return template.to_string();
    }
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let name = &after[..close];
                match vars.iter().find(|(k, _)| *k == name) {
                    Some((_, v)) => out.push_str(v),
                    None => out.push_str(&rest[open..open + close + 2]),
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Display text that is either an i18n key (resolved at render time) or a
/// literal passed through untranslated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum I18nText {
    Key { key: &'static str, vars: Vec<(&'static str, String)> },
    Text(String),
}

impl I18nText {
    pub fn key(key: &'static str) -> Self {
        Self::Key { key, vars: Vec::new() }
    }

    pub fn with(key: &'static str, vars: Vec<(&'static str, String)>) -> Self {
        Self::Key { key, vars }
    }

    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    pub fn resolve(&self, t: Translate) -> String {
        match self {
            Self::Key { key, vars } => {
                let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (*k, v.as_str())).collect();
                t(key, &vars)
            }
            Self::Text(s) => s.clone(),
        }
    }
}

/// English strings for the catalog keys the pure helpers' tests assert on.
#[cfg(test)]
pub(crate) mod test_en {
    use super::interpolate;

    const CATALOG: &[(&str, &str)] = &[
        ("common.noSubject", "(no subject)"),
        ("folder.inbox", "Inbox"),
        ("folder.starred", "Starred"),
        ("folder.snoozed", "Snoozed"),
        ("folder.sent", "Sent"),
        ("folder.drafts", "Drafts"),
        ("folder.archive", "Archive"),
        ("folder.spam", "Spam"),
        ("folder.trash", "Trash"),
        ("threadList.snoozeLaterToday", "Later today (+3h)"),
        ("threadList.snoozeTomorrow", "Tomorrow 9:00"),
        ("threadList.snoozeNextWeek", "Next week Mon 9:00"),
        ("reader.fromLine", "from: {name} <{email}>"),
        ("reader.toLine", "to: {value}"),
        ("reader.ccLine", "cc: {value}"),
        ("reader.attachmentOne", "{count} attachment"),
        ("reader.attachmentMany", "{count} attachments"),
        ("size.b", "{size} B"),
        ("size.kb", "{size} KB"),
        ("size.mb", "{size} MB"),
        ("size.gb", "{size} GB"),
        ("labelColor.red", "Red"),
        ("labelColor.orange", "Orange"),
        ("labelColor.yellow", "Yellow"),
        ("labelColor.green", "Green"),
        ("labelColor.mint", "Mint"),
        ("labelColor.blue", "Blue"),
        ("labelColor.purple", "Purple"),
        ("labelColor.pink", "Pink"),
        ("filter.matchFrom", "From: {value}"),
        ("filter.matchTo", "To: {value}"),
        ("filter.matchSubject", "Subject: {value}"),
        ("filter.matchHasWords", "Has the words: {value}"),
        ("filter.matchDoesntHave", "Doesn't have: {value}"),
        ("filter.matchHasAttachment", "has attachment"),
        ("filter.allMail", "All mail"),
        ("filter.skipInbox", "Skip Inbox"),
        ("filter.markRead", "Mark as read"),
        ("filter.star", "Star it"),
        ("filter.applyLabel", "Apply label {name}"),
        ("filter.delete", "Delete it"),
        ("filter.neverSpam", "Never spam"),
        ("filter.removeLabel", "Remove label {name}"),
        ("filter.needCriterion", "Add at least one search criterion"),
        ("filter.needAction", "Choose at least one action"),
        (
            "reconnect.wrongAccount",
            "You signed in as {actual}, but {expected} is the account that needs reconnecting. Nothing was changed.",
        ),
        ("reconnect.unknownAccount", "That account is no longer on this device. Nothing was changed."),
        ("reconnect.failed", "Reconnecting failed: {error}"),
        ("shortcuts.then", "{first} then {second}"),
        ("ctx.mail.searchFrom", "Search emails from {sender}"),
    ];

    /// The English translator the TS tests import as `t`; unknown keys echo the key.
    pub fn t(key: &str, vars: &[(&str, &str)]) -> String {
        match CATALOG.iter().find(|(k, _)| *k == key) {
            Some((_, tpl)) => interpolate(tpl, vars),
            None => key.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolates_known_placeholders_and_keeps_unknown() {
        assert_eq!(interpolate("a {x} b {y}", &[("x", "1")]), "a 1 b {y}");
        assert_eq!(interpolate("no vars", &[("x", "1")]), "no vars");
        assert_eq!(interpolate("dangling {x", &[("x", "1")]), "dangling {x");
    }

    #[test]
    fn i18n_text_resolves_key_and_passes_literals_through() {
        let t = |k: &str, v: &[(&str, &str)]| format!("{k}:{}", v.len());
        assert_eq!(I18nText::key("a.b").resolve(&t), "a.b:0");
        assert_eq!(I18nText::with("a.b", vec![("n", "1".into())]).resolve(&t), "a.b:1");
        assert_eq!(I18nText::text("Work").resolve(&t), "Work");
    }
}
