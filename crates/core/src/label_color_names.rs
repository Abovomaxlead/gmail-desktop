//! Human-readable names for Gmail's fixed label palette, as i18n keys. Pickers
//! show a swatch plus one of these names instead of a raw hex code; colours
//! outside the palette fall back to the hex itself.

use crate::translate::I18nText;

/// The i18n key naming a palette background, or `None` for an unknown colour.
pub fn label_color_name_key(bg: &str) -> Option<&'static str> {
    Some(match bg {
        "#fb4c2f" => "labelColor.red",
        "#ffad47" => "labelColor.orange",
        "#fad165" => "labelColor.yellow",
        "#16a766" => "labelColor.green",
        "#43d692" => "labelColor.mint",
        "#4a86e8" => "labelColor.blue",
        "#a479e2" => "labelColor.purple",
        "#f691b3" => "labelColor.pink",
        _ => return None,
    })
}

/// Display text for a palette colour: its name key, or the raw hex outside the palette.
pub fn label_color_name(bg: &str) -> I18nText {
    match label_color_name_key(bg) {
        Some(key) => I18nText::key(key),
        None => I18nText::text(bg),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::label_colors::GMAIL_LABEL_COLORS;
    use crate::translate::test_en::t;

    #[test]
    fn readable_english_name_for_known_colours() {
        assert_eq!(label_color_name("#4a86e8").resolve(&t), "Blue");
        assert_eq!(label_color_name("#fb4c2f").resolve(&t), "Red");
        assert_eq!(label_color_name("#43d692").resolve(&t), "Mint");
    }

    #[test]
    fn names_every_palette_entry() {
        for c in GMAIL_LABEL_COLORS {
            let name = label_color_name(c.bg).resolve(&t);
            assert_ne!(name, c.bg);
            assert!(!name.is_empty());
        }
    }

    #[test]
    fn falls_back_to_the_hex_outside_the_palette() {
        assert_eq!(label_color_name("#123456").resolve(&t), "#123456");
    }
}
