//! The sidebar/main view the mail pane is showing (the Rust form of the TS
//! `View` union in `App.tsx`), shared by the pure helpers that depend on it.

/// Which list the mail pane currently shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    Inbox,
    /// A Gmail label (user label or system/synthetic id such as `SPAM`, `ALL`).
    Label { label_id: String, label_name: String },
    Search { query: String },
    Drafts,
    Snoozed,
    Settings,
}
