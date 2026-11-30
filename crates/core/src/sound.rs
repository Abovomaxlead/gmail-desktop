//! Built-in notification-sound identities. Tones are synthesised by the app;
//! `None` fires a silent notification.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NotifySoundId {
    #[default]
    Chime,
    Ding,
    Pop,
    None,
}

impl NotifySoundId {
    pub const ALL: [NotifySoundId; 4] = [Self::Chime, Self::Ding, Self::Pop, Self::None];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Chime => "chime",
            Self::Ding => "ding",
            Self::Pop => "pop",
            Self::None => "none",
        }
    }

    /// Parses a stored id, falling back to the default for unknown values.
    pub fn parse_or_default(s: &str) -> Self {
        Self::ALL.into_iter().find(|v| v.as_str() == s).unwrap_or_default()
    }
}
