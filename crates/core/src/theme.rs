//! Theme setting and its resolution to a concrete light/dark theme.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeSetting {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResolvedTheme {
    Light,
    Dark,
}

/// An explicit light/dark setting always wins; only `System` consults the OS.
pub fn resolve_theme(setting: ThemeSetting, os_prefers_dark: bool) -> ResolvedTheme {
    match setting {
        ThemeSetting::System if os_prefers_dark => ResolvedTheme::Dark,
        ThemeSetting::System | ThemeSetting::Light => ResolvedTheme::Light,
        ThemeSetting::Dark => ResolvedTheme::Dark,
    }
}
