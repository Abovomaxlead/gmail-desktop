//! Keyboard-shortcut types: the action catalog, key chords, and the per-scheme
//! user override maps persisted in `Settings`. The binding engine lives in
//! `shortcut_engine`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShortcutAction {
    Compose,
    FocusSearch,
    NextThread,
    PrevThread,
    Archive,
    Trash,
    Reply,
    ToggleStar,
    CloseThread,
    ClearSearch,
    OpenCheatSheet,
    ReplyAll,
    Forward,
    GotoInbox,
    GotoStarred,
    GotoSnoozed,
    GotoSent,
    GotoDrafts,
    GotoAll,
    SelectThread,
    SelectAll,
    SelectNone,
    SelectRead,
    SelectUnread,
    MarkRead,
    MarkUnread,
    Snooze,
    Undo,
    OpenLabels,
    ArchiveAndPrev,
    ArchiveAndNext,
    ReportSpam,
    Mute,
    MarkImportant,
    MarkNotImportant,
    DeleteForever,
    MoveTo,
    Print,
    SyncNow,
}

/// `ctrl` means Ctrl or Cmd. Matching is on the produced character (layout
/// independent), so `shift` is only compared when a chord declares it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyChord {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ctrl: Option<bool>,
}

/// A single chord or a two-key sequence (e.g. `g` then `i`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ShortcutKeys {
    Single(KeyChord),
    Sequence([KeyChord; 2]),
}

/// One action's override: rebound keys, or `keys: None` = explicitly disabled.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ShortcutOverride {
    pub keys: Option<ShortcutKeys>,
}

/// Absent action = scheme default.
pub type SchemeOverrides = BTreeMap<ShortcutAction, ShortcutOverride>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ShortcutOverrides {
    pub gmail: SchemeOverrides,
    pub outlook: SchemeOverrides,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_read_electron_json() {
        let json = r#"{"gmail":{"archive":{"keys":{"key":"e"}},"gotoInbox":{"keys":[{"key":"g"},{"key":"i"}]},"trash":{"keys":null}},"outlook":{}}"#;
        let o: ShortcutOverrides = serde_json::from_str(json).unwrap();
        assert_eq!(
            o.gmail[&ShortcutAction::Archive].keys,
            Some(ShortcutKeys::Single(KeyChord { key: "e".into(), shift: None, ctrl: None }))
        );
        assert!(matches!(o.gmail[&ShortcutAction::GotoInbox].keys, Some(ShortcutKeys::Sequence(_))));
        assert_eq!(o.gmail[&ShortcutAction::Trash].keys, None);
    }
}
