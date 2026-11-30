//! Pure decision helpers for the UI's loading feedback. `load_placeholder`
//! picks what a pane shows while it has nothing to render yet (content,
//! spinner, blank, or a real empty state) and `is_busy` folds the per-source
//! in-flight flags into the single "something is loading" signal that drives
//! the activity bar.

/// What a pane should render in place of its content.
/// - `Content`: there is something to show, render it.
/// - `Spinner`: still loading and the spinner delay has elapsed.
/// - `Blank`: still loading but too briefly to be worth a spinner (a local
///   SQLite read usually lands inside the delay) — showing nothing beats
///   flashing a spinner, and beats flashing a false "nothing here".
/// - `Empty`: the load finished and there genuinely is nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placeholder {
    Content,
    Spinner,
    Blank,
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadState {
    pub has_content: bool,
    pub loading: bool,
    /// True once `loading` has been continuously true for the spinner delay.
    /// Content always wins over both.
    pub spinner_ready: bool,
}

pub fn load_placeholder(s: LoadState) -> Placeholder {
    if s.has_content {
        Placeholder::Content
    } else if s.loading {
        if s.spinner_ready { Placeholder::Spinner } else { Placeholder::Blank }
    } else {
        Placeholder::Empty
    }
}

/// The in-flight sources the app tracks. Each is a request class rather than a
/// single request: `list` covers store reads for the visible list, `refresh`
/// covers Gmail fetches kicked off by the refresh button / view switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ActivitySources {
    pub list: bool,
    pub reader: bool,
    pub refresh: bool,
    pub remote_search: bool,
}

/// True when any tracked request is still running.
pub fn is_busy(s: ActivitySources) -> bool {
    s.list || s.reader || s.refresh || s.remote_search
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ls(has_content: bool, loading: bool, spinner_ready: bool) -> Placeholder {
        load_placeholder(LoadState { has_content, loading, spinner_ready })
    }

    #[test]
    fn renders_content_whenever_there_is_content() {
        assert_eq!(ls(true, false, false), Placeholder::Content);
        assert_eq!(ls(true, true, true), Placeholder::Content);
    }

    #[test]
    fn spinner_once_the_delay_has_elapsed_on_an_empty_pane() {
        assert_eq!(ls(false, true, true), Placeholder::Spinner);
    }

    #[test]
    fn blank_while_a_load_is_inside_the_spinner_delay() {
        assert_eq!(ls(false, true, false), Placeholder::Blank);
    }

    #[test]
    fn empty_only_when_the_load_finished_with_nothing() {
        assert_eq!(ls(false, false, false), Placeholder::Empty);
        assert_eq!(ls(false, false, true), Placeholder::Empty);
    }

    #[test]
    fn is_busy_when_any_source_is_in_flight() {
        let idle = ActivitySources::default();
        assert!(!is_busy(idle));
        assert!(is_busy(ActivitySources { list: true, ..idle }));
        assert!(is_busy(ActivitySources { reader: true, ..idle }));
        assert!(is_busy(ActivitySources { refresh: true, ..idle }));
        assert!(is_busy(ActivitySources { remote_search: true, ..idle }));
        assert!(is_busy(ActivitySources { list: true, reader: true, refresh: true, remote_search: true }));
    }
}
