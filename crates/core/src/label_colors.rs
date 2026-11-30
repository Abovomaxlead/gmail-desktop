//! Gmail's fixed label colour palette and the lookup that resolves a stored
//! background colour to its required backgroundColor/textColor pair for the
//! labels.create/patch API — Gmail rejects any colour not in this set.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GmailLabelColor {
    pub bg: &'static str,
    pub text: &'static str,
}

pub const GMAIL_LABEL_COLORS: [GmailLabelColor; 8] = [
    GmailLabelColor { bg: "#fb4c2f", text: "#ffffff" },
    GmailLabelColor { bg: "#ffad47", text: "#000000" },
    GmailLabelColor { bg: "#fad165", text: "#000000" },
    GmailLabelColor { bg: "#16a766", text: "#ffffff" },
    GmailLabelColor { bg: "#43d692", text: "#ffffff" },
    GmailLabelColor { bg: "#4a86e8", text: "#ffffff" },
    GmailLabelColor { bg: "#a479e2", text: "#ffffff" },
    GmailLabelColor { bg: "#f691b3", text: "#ffffff" },
];

/// The full Gmail bg/text pair ready for `labels.create`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GmailColorPair {
    pub background_color: &'static str,
    pub text_color: &'static str,
}

/// Resolve a stored background colour (the app persists only
/// `backgroundColor`) to the full Gmail pair. `None` when there is no colour or
/// the background is not part of Gmail's palette.
pub fn gmail_label_color_pair(bg: Option<&str>) -> Option<GmailColorPair> {
    let bg = bg.filter(|b| !b.is_empty())?;
    GMAIL_LABEL_COLORS
        .iter()
        .find(|c| c.bg == bg)
        .map(|c| GmailColorPair { background_color: c.bg, text_color: c.text })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_known_background_to_pair() {
        assert_eq!(
            gmail_label_color_pair(Some("#4a86e8")),
            Some(GmailColorPair { background_color: "#4a86e8", text_color: "#ffffff" })
        );
        assert_eq!(
            gmail_label_color_pair(Some("#fad165")),
            Some(GmailColorPair { background_color: "#fad165", text_color: "#000000" })
        );
    }

    #[test]
    fn none_for_no_color_or_unknown() {
        assert_eq!(gmail_label_color_pair(None), None);
        assert_eq!(gmail_label_color_pair(Some("")), None);
        assert_eq!(gmail_label_color_pair(Some("#123456")), None);
    }

    #[test]
    fn every_palette_entry_round_trips() {
        for c in GMAIL_LABEL_COLORS {
            assert_eq!(
                gmail_label_color_pair(Some(c.bg)),
                Some(GmailColorPair { background_color: c.bg, text_color: c.text })
            );
        }
    }
}
