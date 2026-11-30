//! Pure helpers for the Filters & Blocked tab: rendering a Gmail filter as two
//! human-readable lines ("Matches:" / "Do this:"), the block-address ⇄ filter
//! equivalence (a block is a from-only filter that trashes mail), and filter
//! spec validation. No I/O — callers feed these `FilterRow`s fetched from the
//! backend and the app's `LabelRow`s.

use crate::translate::Translate;
use crate::types::{FilterActions, FilterCriteria, FilterRow, FilterSpec, LabelRow};

/// Gmail system label ids the curated action set maps to.
pub mod sys {
    pub const INBOX: &str = "INBOX";
    pub const UNREAD: &str = "UNREAD";
    pub const STARRED: &str = "STARRED";
    pub const TRASH: &str = "TRASH";
    pub const SPAM: &str = "SPAM";
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterDescription {
    pub matches: String,
    pub actions: String,
}

fn label_name<'a>(id: &'a str, labels: &'a [LabelRow]) -> &'a str {
    labels.iter().find(|l| l.id == id).map_or(id, |l| l.name.as_str())
}

fn non_empty(v: &Option<String>) -> bool {
    v.as_deref().is_some_and(|s| !s.trim().is_empty())
}

/// The "Matches:" line — criteria in a fixed canonical order, comma-joined.
/// Empty criteria render as "All mail".
pub fn describe_matches(filter: &FilterRow, t: Translate) -> String {
    let c = &filter.criteria;
    let mut parts: Vec<String> = Vec::new();
    let mut push_value = |key: &str, v: &Option<String>| {
        if non_empty(v) {
            parts.push(t(key, &[("value", v.as_deref().unwrap_or_default())]));
        }
    };
    push_value("filter.matchFrom", &c.from);
    push_value("filter.matchTo", &c.to);
    push_value("filter.matchSubject", &c.subject);
    push_value("filter.matchHasWords", &c.query);
    push_value("filter.matchDoesntHave", &c.negated_query);
    if c.has_attachment == Some(true) {
        parts.push(t("filter.matchHasAttachment", &[]));
    }
    if parts.is_empty() { t("filter.allMail", &[]) } else { parts.join(", ") }
}

/// The "Do this:" line — curated actions in canonical order; any other
/// add/remove label renders as Apply/Remove label <name>, unknown ids raw.
pub fn describe_actions(filter: &FilterRow, labels: &[LabelRow], t: Translate) -> String {
    let add = &filter.actions.add_label_ids;
    let remove = &filter.actions.remove_label_ids;
    let has = |list: &[String], id: &str| list.iter().any(|x| x == id);
    let mut parts: Vec<String> = Vec::new();
    if has(remove, sys::INBOX) {
        parts.push(t("filter.skipInbox", &[]));
    }
    if has(remove, sys::UNREAD) {
        parts.push(t("filter.markRead", &[]));
    }
    if has(add, sys::STARRED) {
        parts.push(t("filter.star", &[]));
    }
    for id in add {
        if id == sys::STARRED || id == sys::TRASH {
            continue;
        }
        parts.push(t("filter.applyLabel", &[("name", label_name(id, labels))]));
    }
    if has(add, sys::TRASH) {
        parts.push(t("filter.delete", &[]));
    }
    if has(remove, sys::SPAM) {
        parts.push(t("filter.neverSpam", &[]));
    }
    for id in remove {
        if id == sys::INBOX || id == sys::UNREAD || id == sys::SPAM {
            continue;
        }
        parts.push(t("filter.removeLabel", &[("name", label_name(id, labels))]));
    }
    parts.join(", ")
}

pub fn filter_describe(filter: &FilterRow, labels: &[LabelRow], t: Translate) -> FilterDescription {
    FilterDescription { matches: describe_matches(filter, t), actions: describe_actions(filter, labels, t) }
}

/// A block filter is EXACTLY `{criteria.from: addr}` + `{addLabelIds:[TRASH]}`
/// with no other criteria and no other actions. Returns the blocked address.
pub fn is_block_filter(filter: &FilterRow) -> Option<String> {
    let c = &filter.criteria;
    if !non_empty(&c.from) {
        return None;
    }
    let only_from = c.to.is_none()
        && c.subject.is_none()
        && c.query.is_none()
        && c.negated_query.is_none()
        && c.has_attachment.is_none();
    if !only_from {
        return None;
    }
    let FilterActions { add_label_ids, remove_label_ids } = &filter.actions;
    if !remove_label_ids.is_empty() {
        return None;
    }
    if add_label_ids.len() != 1 || add_label_ids[0] != sys::TRASH {
        return None;
    }
    c.from.clone()
}

/// The inverse: the filter spec that blocks an address (send it to Trash).
pub fn block_filter_for(addr: &str) -> FilterSpec {
    FilterSpec {
        criteria: FilterCriteria { from: Some(addr.to_string()), ..FilterCriteria::default() },
        actions: FilterActions { add_label_ids: vec![sys::TRASH.to_string()], remove_label_ids: Vec::new() },
    }
}

/// A creatable filter needs at least one criterion AND at least one action.
/// Returns an error message when invalid.
pub fn filter_spec_validate(spec: &FilterSpec, t: Translate) -> Option<String> {
    let c = &spec.criteria;
    let has_criterion = non_empty(&c.from)
        || non_empty(&c.to)
        || non_empty(&c.subject)
        || non_empty(&c.query)
        || non_empty(&c.negated_query)
        || c.has_attachment == Some(true);
    if !has_criterion {
        return Some(t("filter.needCriterion", &[]));
    }
    if spec.actions.add_label_ids.is_empty() && spec.actions.remove_label_ids.is_empty() {
        return Some(t("filter.needAction", &[]));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::test_en::t;
    use crate::types::{LabelListVisibility, LabelType, MessageListVisibility};

    fn label(id: &str, name: &str) -> LabelRow {
        LabelRow {
            id: id.into(),
            name: name.into(),
            kind: LabelType::User,
            color: None,
            count: 0,
            unread_count: 0,
            label_list_visibility: LabelListVisibility::Show,
            message_list_visibility: MessageListVisibility::Show,
        }
    }

    fn labels() -> Vec<LabelRow> {
        vec![label("Label_1", "Work"), label("Label_2", "Receipts")]
    }

    fn filter(criteria: FilterCriteria, add: &[&str], remove: &[&str]) -> FilterRow {
        FilterRow {
            id: "f1".into(),
            criteria,
            actions: FilterActions {
                add_label_ids: add.iter().map(|s| s.to_string()).collect(),
                remove_label_ids: remove.iter().map(|s| s.to_string()).collect(),
            },
        }
    }

    fn from(v: &str) -> FilterCriteria {
        FilterCriteria { from: Some(v.into()), ..FilterCriteria::default() }
    }

    #[test]
    fn matches_line() {
        assert_eq!(describe_matches(&filter(FilterCriteria::default(), &[], &[]), &t), "All mail");
        let c = FilterCriteria { has_attachment: Some(true), ..from("foo@bar.com") };
        assert_eq!(describe_matches(&filter(c, &[], &[]), &t), "From: foo@bar.com, has attachment");
        let all = FilterCriteria {
            from: Some("a@x.com".into()),
            to: Some("b@y.com".into()),
            subject: Some("Invoice".into()),
            query: Some("urgent".into()),
            negated_query: Some("newsletter".into()),
            has_attachment: None,
        };
        assert_eq!(
            filter_describe(&filter(all, &[], &[]), &labels(), &t).matches,
            "From: a@x.com, To: b@y.com, Subject: Invoice, Has the words: urgent, Doesn't have: newsletter"
        );
    }

    #[test]
    fn actions_line() {
        let f = filter(from("x@y.com"), &["Label_1"], &["INBOX", "SPAM"]);
        assert_eq!(filter_describe(&f, &labels(), &t).actions, "Skip Inbox, Apply label Work, Never spam");
        let f = filter(FilterCriteria::default(), &["STARRED", "TRASH"], &["UNREAD"]);
        assert_eq!(filter_describe(&f, &labels(), &t).actions, "Mark as read, Star it, Delete it");
        let f = filter(FilterCriteria::default(), &["Label_999"], &[]);
        assert_eq!(filter_describe(&f, &labels(), &t).actions, "Apply label Label_999");
    }

    #[test]
    fn is_block_filter_cases() {
        let ok = filter(from("spam@bad.com"), &["TRASH"], &[]);
        assert_eq!(is_block_filter(&ok).as_deref(), Some("spam@bad.com"));
        let extra_criterion = filter(FilterCriteria { subject: Some("x".into()), ..from("spam@bad.com") }, &["TRASH"], &[]);
        assert_eq!(is_block_filter(&extra_criterion), None);
        assert_eq!(is_block_filter(&filter(from("spam@bad.com"), &["TRASH", "STARRED"], &[])), None);
        assert_eq!(is_block_filter(&filter(from("spam@bad.com"), &["TRASH"], &["INBOX"])), None);
        assert_eq!(is_block_filter(&filter(from("spam@bad.com"), &["STARRED"], &[])), None);
        let no_from = filter(FilterCriteria { subject: Some("x".into()), ..FilterCriteria::default() }, &["TRASH"], &[]);
        assert_eq!(is_block_filter(&no_from), None);
    }

    #[test]
    fn block_filter_for_builds_spec_and_round_trips() {
        let spec = block_filter_for("nope@x.com");
        assert_eq!(spec.criteria, from("nope@x.com"));
        assert_eq!(spec.actions, FilterActions { add_label_ids: vec!["TRASH".into()], remove_label_ids: vec![] });
        let row = FilterRow { id: "f".into(), criteria: block_filter_for("round@trip.com").criteria, actions: block_filter_for("round@trip.com").actions };
        assert_eq!(is_block_filter(&row).as_deref(), Some("round@trip.com"));
    }

    #[test]
    fn spec_validation() {
        let star = FilterActions { add_label_ids: vec!["STARRED".into()], remove_label_ids: vec![] };
        let spec = |criteria, actions| FilterSpec { criteria, actions };
        assert_eq!(filter_spec_validate(&spec(from("a@b.com"), star.clone()), &t), None);
        let attach = FilterCriteria { has_attachment: Some(true), ..FilterCriteria::default() };
        let skip = FilterActions { add_label_ids: vec![], remove_label_ids: vec!["INBOX".into()] };
        assert_eq!(filter_spec_validate(&spec(attach, skip), &t), None);
        assert_eq!(
            filter_spec_validate(&spec(FilterCriteria::default(), star.clone()), &t).as_deref(),
            Some("Add at least one search criterion")
        );
        assert_eq!(
            filter_spec_validate(&spec(from("a@b.com"), FilterActions::default()), &t).as_deref(),
            Some("Choose at least one action")
        );
        assert_eq!(
            filter_spec_validate(&spec(from("   "), star), &t).as_deref(),
            Some("Add at least one search criterion")
        );
    }
}
