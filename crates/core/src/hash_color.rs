//! Deterministic avatar colour picker. Hashes an input string (typically a
//! sender's email/name) to a stable index into the design's fixed 8-colour
//! avatar palette, so the same sender always renders with the same colour.

/// Ported verbatim from `docs/design/Gmail.dc.html` (`Component.hashColor`).
pub const AVATAR_COLORS: [&str; 8] =
    ["#0b57d0", "#188038", "#a142f4", "#e8710a", "#d93025", "#12a4af", "#c5221f", "#1a73e8"];

/// Same arithmetic as the TS original (`h = code + ((h << 5) - h)` with the
/// shift truncating to int32 but the subtraction not), over UTF-16 code units,
/// so a sender keeps the colour the Electron build gave them.
pub fn hash_color(s: &str) -> &'static str {
    let mut h: i64 = 0;
    for unit in s.encode_utf16() {
        let shifted = i64::from((h as i32).wrapping_shl(5));
        h = i64::from(unit) + (shifted - h);
    }
    AVATAR_COLORS[(h.unsigned_abs() % AVATAR_COLORS.len() as u64) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn returns_a_colour_from_the_design_palette() {
        assert!(AVATAR_COLORS.contains(&hash_color("Ada Lovelace<ada@example.com>")));
    }

    #[test]
    fn is_deterministic() {
        assert_eq!(hash_color("sender@example.com"), hash_color("sender@example.com"));
    }

    #[test]
    fn varies_across_inputs() {
        let colors: HashSet<_> = ["a@a.com", "b@b.com", "c@c.com", "d@d.com", "e@e.com", "f@f.com", "g@g.com", "h@h.com"]
            .into_iter()
            .map(hash_color)
            .collect();
        assert!(colors.len() > 1);
    }

    #[test]
    fn matches_the_js_reference_values() {
        // Computed with the original TS function.
        assert_eq!(hash_color(""), "#0b57d0"); // h = 0 -> index 0
        assert_eq!(hash_color("a"), AVATAR_COLORS[97 % 8]); // single unit: h = 97
        // "ab": h1 = 97; h2 = 98 + ((97<<5) - 97) = 98 + 3007 = 3105; 3105 % 8 = 1
        assert_eq!(hash_color("ab"), AVATAR_COLORS[1]);
    }
}
