//! The persisted app settings (`Settings`, defaults) and the small pure helpers
//! that depend on them: accent palette, density/width presets and the compose
//! signature append/fallback logic.

use serde::{Deserialize, Serialize};

use crate::shortcuts::ShortcutOverrides;
use crate::theme::ThemeSetting;

macro_rules! numeric_enum {
    ($(#[$m:meta])* $name:ident { $($variant:ident = $value:literal),+ $(,)? } default $default:ident) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(try_from = "u32", into = "u32")]
        pub enum $name { $($variant),+ }

        impl Default for $name {
            fn default() -> Self { Self::$default }
        }

        impl $name {
            pub const ALL: &[$name] = &[$(Self::$variant),+];
            pub fn value(self) -> u32 {
                match self { $(Self::$variant => $value),+ }
            }
        }

        impl From<$name> for u32 {
            fn from(v: $name) -> u32 { v.value() }
        }

        impl TryFrom<u32> for $name {
            type Error = String;
            fn try_from(v: u32) -> Result<Self, String> {
                match v {
                    $($value => Ok(Self::$variant),)+
                    other => Err(format!("invalid {} value {other}", stringify!($name))),
                }
            }
        }
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AccentName {
    #[default]
    Blue,
    Red,
    Green,
    Purple,
}

impl AccentName {
    pub const ALL: [AccentName; 4] = [Self::Blue, Self::Red, Self::Green, Self::Purple];

    /// Design accent palette as 0xRRGGBB.
    pub fn rgb(self) -> u32 {
        match self {
            Self::Blue => 0x0b57d0,
            Self::Red => 0xd93025,
            Self::Green => 0x188038,
            Self::Purple => 0x8430ce,
        }
    }
}

numeric_enum!(
    /// Global UI zoom percentage.
    UiScale { S90 = 90, S100 = 100, S110 = 110, S125 = 125 } default S100
);
numeric_enum!(
    /// Seconds the outbox holds a sent message before it leaves (undo send).
    UndoSendSeconds { S5 = 5, S10 = 10, S20 = 20, S30 = 30 } default S10
);
numeric_enum!(
    /// Threads per page in paginated views.
    PageSize { P25 = 25, P50 = 50, P100 = 100 } default P50
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PaneLayout {
    #[default]
    Right,
    Bottom,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PanelWidth {
    Narrow,
    #[default]
    Normal,
    Wide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ReaderWidth {
    Comfortable,
    #[default]
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AttachmentsPosition {
    #[default]
    Top,
    Bottom,
}

/// How the inbox is ordered/sectioned. Non-default types float a priority group to the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum InboxType {
    #[default]
    Default,
    Unread,
    Starred,
    Important,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NotifClick {
    #[default]
    Open,
    Focus,
}

/// The app's own UI language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AppLanguage {
    #[default]
    En,
    Nl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ShortcutScheme {
    #[default]
    Gmail,
    Outlook,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuietHours {
    pub enabled: bool,
    /// "HH:MM"
    pub start: String,
    /// "HH:MM"
    pub end: String,
}

impl Default for QuietHours {
    fn default() -> Self {
        Self { enabled: false, start: "22:00".into(), end: "08:00".into() }
    }
}

/// Global (not per-account) settings. Unknown/missing keys fall back to defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub density: Density,
    pub pane_right: bool,
    pub shortcuts: bool,
    pub accent: AccentName,
    pub signature: String,
    pub theme: ThemeSetting,
    pub dnd: bool,
    pub quiet_hours: QuietHours,
    /// Notify for Promotions/Social mail too.
    pub notify_marketing: bool,
    pub sidebar_collapsed: bool,
    pub auto_start: bool,
    /// Load remote images automatically, bypassing the per-sender allowlist.
    pub auto_load_images: bool,
    pub notif_click: NotifClick,
    pub undo_send_seconds: UndoSendSeconds,
    pub page_size: PageSize,
    pub app_language: AppLanguage,
    pub shortcut_scheme: ShortcutScheme,
    pub shortcut_overrides: ShortcutOverrides,
    pub ui_scale: UiScale,
    pub pane_layout: PaneLayout,
    pub list_width: PanelWidth,
    pub sidebar_width: PanelWidth,
    pub reader_width: ReaderWidth,
    pub attachments_position: AttachmentsPosition,
    /// System-view keys hidden from the sidebar.
    pub hidden_system_views: Vec<String>,
    pub sidebar_density: Density,
    pub inbox_type: InboxType,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            density: Density::Comfortable,
            pane_right: true,
            shortcuts: true,
            accent: AccentName::Blue,
            signature: String::new(),
            theme: ThemeSetting::System,
            dnd: false,
            quiet_hours: QuietHours::default(),
            notify_marketing: false,
            sidebar_collapsed: false,
            auto_start: false,
            auto_load_images: true,
            notif_click: NotifClick::Open,
            undo_send_seconds: UndoSendSeconds::S10,
            page_size: PageSize::P50,
            app_language: AppLanguage::En,
            shortcut_scheme: ShortcutScheme::Gmail,
            shortcut_overrides: ShortcutOverrides::default(),
            ui_scale: UiScale::S100,
            pane_layout: PaneLayout::Right,
            list_width: PanelWidth::Normal,
            sidebar_width: PanelWidth::Normal,
            reader_width: ReaderWidth::Full,
            attachments_position: AttachmentsPosition::Top,
            hidden_system_views: Vec::new(),
            sidebar_density: Density::Comfortable,
            inbox_type: InboxType::Default,
        }
    }
}

/// Thread-list row padding (vertical, horizontal) in px.
pub fn density_padding(density: Density) -> (f32, f32) {
    match density {
        Density::Compact => (6.0, 12.0),
        Density::Comfortable => (10.0, 16.0),
    }
}

/// Thread-list column (min, max) width in px for a width preset.
pub fn list_column_range(width: PanelWidth) -> (f32, f32) {
    match width {
        PanelWidth::Narrow => (300.0, 340.0),
        PanelWidth::Normal => (340.0, 420.0),
        PanelWidth::Wide => (420.0, 520.0),
    }
}

pub fn sidebar_width_px(width: PanelWidth) -> f32 {
    match width {
        PanelWidth::Narrow => 208.0,
        PanelWidth::Normal => 256.0,
        PanelWidth::Wide => 304.0,
    }
}

/// Max reader content width in px, or `None` for full width.
pub fn reader_max_width(width: ReaderWidth) -> Option<f32> {
    match width {
        ReaderWidth::Comfortable => Some(720.0),
        ReaderWidth::Full => None,
    }
}

pub fn ui_zoom(scale: UiScale) -> f32 {
    scale.value() as f32 / 100.0
}

/// Drops hidden system-view keys while preserving order.
pub fn visible_system_views<'a>(all: &[&'a str], hidden: &[String]) -> Vec<&'a str> {
    all.iter().copied().filter(|k| !hidden.iter().any(|h| h == k)).collect()
}

/// RFC 3676 signature separator.
pub const SIGNATURE_SEPARATOR: &str = "\n\n-- \n";

/// Appends a signature to a brand-new compose body; a blank signature adds nothing.
pub fn append_signature(body: &str, signature: &str) -> String {
    if signature.trim().is_empty() {
        body.to_string()
    } else {
        format!("{body}{SIGNATURE_SEPARATOR}{signature}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureSource {
    Server,
    Cache,
    Legacy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureResolution {
    pub value: String,
    pub source: SignatureSource,
}

/// Signature fallback ladder: server value, then per-account cache, then the
/// legacy global signature. An empty string is a real value and wins.
pub fn resolve_signature(server: Option<&str>, cache: Option<&str>, legacy: &str) -> SignatureResolution {
    match (server, cache) {
        (Some(s), _) => SignatureResolution { value: s.to_string(), source: SignatureSource::Server },
        (None, Some(c)) => SignatureResolution { value: c.to_string(), source: SignatureSource::Cache },
        (None, None) => SignatureResolution { value: legacy.to_string(), source: SignatureSource::Legacy },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_read_partial_electron_json() {
        let s: Settings = serde_json::from_str(r#"{"density":"compact","uiScale":125,"pageSize":25,"quietHours":{"enabled":true,"start":"21:00","end":"07:00"}}"#).unwrap();
        assert_eq!(s.density, Density::Compact);
        assert_eq!(s.ui_scale, UiScale::S125);
        assert_eq!(s.page_size, PageSize::P25);
        assert!(s.quiet_hours.enabled);
        assert_eq!(s.undo_send_seconds, UndoSendSeconds::S10);
        assert!(serde_json::from_str::<Settings>(r#"{"uiScale":77}"#).is_err());
    }

    #[test]
    fn signature_ladder_prefers_server_then_cache() {
        assert_eq!(resolve_signature(Some(""), Some("c"), "l").source, SignatureSource::Server);
        assert_eq!(resolve_signature(None, Some("c"), "l").value, "c");
        assert_eq!(resolve_signature(None, None, "l").source, SignatureSource::Legacy);
        assert_eq!(append_signature("hi", "  "), "hi");
        assert_eq!(append_signature("hi", "S"), "hi\n\n-- \nS");
    }
}
