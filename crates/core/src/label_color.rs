//! Maps arbitrary Gmail label hex colours onto the app's fixed design chip
//! palette: the nearest design colour pair (by RGB distance), falling back to a
//! neutral grey chip when the colour is missing or unparseable.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LabelColorPair {
    pub fg: &'static str,
    pub bg: &'static str,
}

/// Neutral chip used when a thread has no user label, or the label has no colour.
pub const FALLBACK_PAIR: LabelColorPair = LabelColorPair { fg: "#5f6368", bg: "#f1f3f4" };

struct DesignPair {
    /// Representative swatch colour.
    c: &'static str,
    pair: LabelColorPair,
}

/// The design's LABELS palette (`docs/design/Gmail.dc.html`, `LABELS`).
const DESIGN_LABEL_PAIRS: [DesignPair; 6] = [
    DesignPair { c: "#0b57d0", pair: LabelColorPair { fg: "#0b57d0", bg: "#e8f0fe" } }, // work
    DesignPair { c: "#188038", pair: LabelColorPair { fg: "#188038", bg: "#e6f4ea" } }, // finance
    DesignPair { c: "#12a4af", pair: LabelColorPair { fg: "#00777f", bg: "#e0f7f9" } }, // travel
    DesignPair { c: "#8430ce", pair: LabelColorPair { fg: "#8430ce", bg: "#f3e8fd" } }, // news
    DesignPair { c: "#1a73e8", pair: LabelColorPair { fg: "#1a73e8", bg: "#e8f0fe" } }, // social
    DesignPair { c: "#e37400", pair: LabelColorPair { fg: "#b06000", bg: "#fef7e0" } }, // promo
];

/// Parses `#rrggbb` (case-insensitive, surrounding whitespace ignored).
pub fn hex_to_rgb(hex: &str) -> Option<[i32; 3]> {
    let digits = hex.trim().strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(digits, 16).ok()?;
    Some([((n >> 16) & 255) as i32, ((n >> 8) & 255) as i32, (n & 255) as i32])
}

fn distance_sq(a: [i32; 3], b: [i32; 3]) -> i32 {
    (0..3).map(|i| (a[i] - b[i]).pow(2)).sum()
}

/// Maps a Gmail label's raw hex colour to the nearest Gmail design chip pair
/// (nearest by RGB distance to each pair's representative swatch).
pub fn map_label_color_to_design_pair(color: Option<&str>) -> LabelColorPair {
    let Some(rgb) = color.and_then(hex_to_rgb) else {
        return FALLBACK_PAIR;
    };
    let mut best = FALLBACK_PAIR;
    let mut best_dist = i32::MAX;
    for d in &DESIGN_LABEL_PAIRS {
        let Some(pair_rgb) = hex_to_rgb(d.c) else { continue };
        let dist = distance_sq(rgb, pair_rgb);
        if dist < best_dist {
            best_dist = dist;
            best = d.pair;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(fg: &'static str, bg: &'static str) -> LabelColorPair {
        LabelColorPair { fg, bg }
    }

    #[test]
    fn maps_design_colours_to_their_chip_pairs() {
        assert_eq!(map_label_color_to_design_pair(Some("#0b57d0")), pair("#0b57d0", "#e8f0fe"));
        assert_eq!(map_label_color_to_design_pair(Some("#188038")), pair("#188038", "#e6f4ea"));
        assert_eq!(map_label_color_to_design_pair(Some("#12a4af")), pair("#00777f", "#e0f7f9"));
        assert_eq!(map_label_color_to_design_pair(Some("#8430ce")), pair("#8430ce", "#f3e8fd"));
        assert_eq!(map_label_color_to_design_pair(Some("#e37400")), pair("#b06000", "#fef7e0"));
    }

    #[test]
    fn maps_gmail_palette_colours_to_the_nearest_pair() {
        assert_eq!(map_label_color_to_design_pair(Some("#16a766")), pair("#188038", "#e6f4ea"));
        assert_eq!(map_label_color_to_design_pair(Some("#4a86e8")), pair("#1a73e8", "#e8f0fe"));
        assert_eq!(map_label_color_to_design_pair(Some("#fb4c2f")), pair("#b06000", "#fef7e0"));
    }

    #[test]
    fn falls_back_to_neutral_grey() {
        assert_eq!(map_label_color_to_design_pair(None), pair("#5f6368", "#f1f3f4"));
        assert_eq!(map_label_color_to_design_pair(Some("not-a-color")), pair("#5f6368", "#f1f3f4"));
    }
}
