//! Thread-list multi-select logic: a toggle/range selection reducer plus bulk
//! "select where" helpers (all/none/read/unread) for the star-select
//! shortcuts. Pure state transitions — the list view owns the actual
//! selected-id set and anchor and calls into these on user interaction.
//!
//! The list keeps a set of selected thread ids plus an `anchor_id` (the last row
//! the user explicitly toggled/ctrl-clicked). A plain toggle moves the anchor; a
//! shift-range re-selects `anchor..target` in the current visible order without
//! moving the anchor, so successive shift-clicks re-range from the same origin.
//! Ranges are purely *additive*: every id between anchor and target (inclusive)
//! becomes selected and nothing outside the range is touched (Gmail semantics).

use std::collections::HashSet;

use crate::types::ThreadRow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionMode {
    Toggle,
    Range,
}

#[derive(Debug, Clone, Copy)]
pub struct NextSelectionInput<'a> {
    /// Thread ids in the current visible list order (flattened across date groups).
    pub ordered_ids: &'a [String],
    /// Current selection; never mutated.
    pub selected: &'a HashSet<String>,
    /// The last explicitly toggled/ctrl-clicked row, if any.
    pub anchor_id: Option<&'a str>,
    /// The row the user just acted on.
    pub target_id: &'a str,
    pub mode: SelectionMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextSelectionResult {
    pub selected: HashSet<String>,
    pub anchor_id: Option<String>,
}

fn toggle(selected: &HashSet<String>, target_id: &str) -> NextSelectionResult {
    let mut next = selected.clone();
    if !next.remove(target_id) {
        next.insert(target_id.to_string());
    }
    // A plain toggle/ctrl-click always (re)sets the anchor to the acted-on row.
    NextSelectionResult { selected: next, anchor_id: Some(target_id.to_string()) }
}

pub fn next_selection(input: NextSelectionInput) -> NextSelectionResult {
    let NextSelectionInput { ordered_ids, selected, anchor_id, target_id, mode } = input;

    if mode == SelectionMode::Toggle {
        return toggle(selected, target_id);
    }

    // range: select anchor..target inclusive, additively, without moving the anchor.
    let anchor_idx = anchor_id.and_then(|a| ordered_ids.iter().position(|id| id == a));
    let target_idx = ordered_ids.iter().position(|id| id == target_id);
    // No anchor, or the anchor/target fell off the current page: there is no
    // range to draw, so degrade to a plain toggle (which also establishes the anchor).
    let (Some(anchor_idx), Some(target_idx)) = (anchor_idx, target_idx) else {
        return toggle(selected, target_id);
    };

    let (lo, hi) = (anchor_idx.min(target_idx), anchor_idx.max(target_idx));
    let mut next = selected.clone();
    next.extend(ordered_ids[lo..=hi].iter().cloned());
    NextSelectionResult { selected: next, anchor_id: anchor_id.map(str::to_string) }
}

/// Bulk select for the star-select shortcuts (`*` then a/n/r/u; Ctrl+A): the
/// whole visible page, none of it, or its read/unread rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectFilter {
    All,
    None,
    Read,
    Unread,
}

pub fn select_where(threads: &[ThreadRow], filter: SelectFilter) -> HashSet<String> {
    let pick = |keep: &dyn Fn(&ThreadRow) -> bool| -> HashSet<String> {
        threads.iter().filter(|t| keep(t)).map(|t| t.id.clone()).collect()
    };
    match filter {
        SelectFilter::All => pick(&|_| true),
        SelectFilter::None => HashSet::new(),
        SelectFilter::Read => pick(&|t| !t.unread),
        SelectFilter::Unread => pick(&|t| t.unread),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order() -> Vec<String> {
        ["a", "b", "c", "d", "e"].iter().map(|s| s.to_string()).collect()
    }

    fn sel(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    fn sorted(s: &HashSet<String>) -> Vec<&str> {
        let mut v: Vec<&str> = s.iter().map(String::as_str).collect();
        v.sort();
        v
    }

    fn run(selected: &HashSet<String>, anchor: Option<&str>, target: &str, mode: SelectionMode) -> NextSelectionResult {
        let ids = order();
        next_selection(NextSelectionInput { ordered_ids: &ids, selected, anchor_id: anchor, target_id: target, mode })
    }

    #[test]
    fn toggle_on_adds_target_and_moves_anchor() {
        let r = run(&sel(&[]), None, "c", SelectionMode::Toggle);
        assert_eq!(sorted(&r.selected), ["c"]);
        assert_eq!(r.anchor_id.as_deref(), Some("c"));
    }

    #[test]
    fn toggle_off_removes_target_but_still_moves_anchor() {
        let r = run(&sel(&["c"]), Some("a"), "c", SelectionMode::Toggle);
        assert!(r.selected.is_empty());
        assert_eq!(r.anchor_id.as_deref(), Some("c"));
    }

    #[test]
    fn toggle_keeps_other_selections() {
        let r = run(&sel(&["a", "e"]), Some("a"), "c", SelectionMode::Toggle);
        assert_eq!(sorted(&r.selected), ["a", "c", "e"]);
        assert_eq!(r.anchor_id.as_deref(), Some("c"));
    }

    #[test]
    fn range_forward_and_backward_are_inclusive() {
        let fwd = run(&sel(&[]), Some("b"), "d", SelectionMode::Range);
        assert_eq!(sorted(&fwd.selected), ["b", "c", "d"]);
        assert_eq!(fwd.anchor_id.as_deref(), Some("b"));
        let back = run(&sel(&[]), Some("d"), "b", SelectionMode::Range);
        assert_eq!(sorted(&back.selected), ["b", "c", "d"]);
        assert_eq!(back.anchor_id.as_deref(), Some("d"));
    }

    #[test]
    fn range_is_additive() {
        let r = run(&sel(&["a"]), Some("b"), "d", SelectionMode::Range);
        assert_eq!(sorted(&r.selected), ["a", "b", "c", "d"]);
        assert_eq!(r.anchor_id.as_deref(), Some("b"));
    }

    #[test]
    fn range_does_not_move_the_anchor() {
        let first = run(&sel(&[]), Some("b"), "d", SelectionMode::Range);
        let second = run(&first.selected, first.anchor_id.as_deref(), "e", SelectionMode::Range);
        assert_eq!(sorted(&second.selected), ["b", "c", "d", "e"]);
        assert_eq!(second.anchor_id.as_deref(), Some("b"));
    }

    #[test]
    fn range_without_anchor_or_with_anchor_off_page_falls_back_to_toggle() {
        let none = run(&sel(&[]), None, "c", SelectionMode::Range);
        assert_eq!(sorted(&none.selected), ["c"]);
        assert_eq!(none.anchor_id.as_deref(), Some("c"));
        let gone = run(&sel(&["a"]), Some("zzz"), "c", SelectionMode::Range);
        assert_eq!(sorted(&gone.selected), ["a", "c"]);
        assert_eq!(gone.anchor_id.as_deref(), Some("c"));
    }

    #[test]
    fn same_range_twice_is_idempotent() {
        let once = run(&sel(&[]), Some("b"), "d", SelectionMode::Range);
        let twice = run(&once.selected, once.anchor_id.as_deref(), "d", SelectionMode::Range);
        assert_eq!(sorted(&twice.selected), ["b", "c", "d"]);
        assert_eq!(twice.anchor_id.as_deref(), Some("b"));
    }

    #[test]
    fn range_from_an_anchor_to_itself_selects_just_that_one() {
        let r = run(&sel(&[]), Some("c"), "c", SelectionMode::Range);
        assert_eq!(sorted(&r.selected), ["c"]);
        assert_eq!(r.anchor_id.as_deref(), Some("c"));
    }

    #[test]
    fn does_not_mutate_the_input_selection() {
        let input = sel(&["a"]);
        run(&input, Some("b"), "d", SelectionMode::Range);
        assert_eq!(sorted(&input), ["a"]);
    }

    fn thread(id: &str, unread: bool) -> ThreadRow {
        ThreadRow {
            id: id.into(),
            snippet: String::new(),
            subject: String::new(),
            participants: String::new(),
            last_message_at: 0,
            unread,
            label_ids: vec![],
        }
    }

    #[test]
    fn select_where_filters() {
        let threads = [thread("a", true), thread("b", false), thread("c", true)];
        assert_eq!(sorted(&select_where(&threads, SelectFilter::All)), ["a", "b", "c"]);
        assert!(select_where(&threads, SelectFilter::None).is_empty());
        assert_eq!(sorted(&select_where(&threads, SelectFilter::Read)), ["b"]);
        assert_eq!(sorted(&select_where(&threads, SelectFilter::Unread)), ["a", "c"]);
        for f in [SelectFilter::All, SelectFilter::None, SelectFilter::Read, SelectFilter::Unread] {
            assert!(select_where(&[], f).is_empty());
        }
    }
}
