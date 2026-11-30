//! Human-readable byte-size formatter for attachments ("337.6 KB", "4.2 MB").
//! Rounds to at most one decimal; the unit sentence is an i18n key.

use crate::translate::Translate;

const KB: u64 = 1024;
const MB: u64 = KB * 1024;
const GB: u64 = MB * 1024;

/// Rounds half up to one decimal like `Math.round(n * 10) / 10`.
fn round1(n: f64) -> f64 {
    (n * 10.0 + 0.5).floor() / 10.0
}

/// A number with at most one decimal and no trailing ".0".
fn plain(n: f64) -> String {
    if n.fract() == 0.0 { format!("{n:.0}") } else { format!("{n:.1}") }
}

/// The unit i18n key (`size.b|kb|mb|gb`) and the `{size}` value for `bytes`.
pub fn size_parts(bytes: u64) -> (&'static str, String) {
    if bytes < KB {
        ("size.b", bytes.to_string())
    } else if bytes < MB {
        ("size.kb", plain(round1(bytes as f64 / KB as f64)))
    } else if bytes < GB {
        ("size.mb", plain(round1(bytes as f64 / MB as f64)))
    } else {
        ("size.gb", plain(round1(bytes as f64 / GB as f64)))
    }
}

/// Human-readable attachment size, localised through `t`.
pub fn format_size(bytes: u64, t: Translate) -> String {
    let (key, size) = size_parts(bytes);
    t(key, &[("size", &size)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::test_en::t;

    #[test]
    fn cases() {
        let cases: [(u64, &str); 11] = [
            (0, "0 B"),
            (500, "500 B"),
            (1023, "1023 B"),
            (1024, "1 KB"),
            (1536, "1.5 KB"),
            (345_678, "337.6 KB"),
            (1_048_576, "1 MB"),
            (4_404_019, "4.2 MB"),
            (20 * 1024 * 1024, "20 MB"),
            (1_073_741_824, "1 GB"),
            (1_664_299_828, "1.6 GB"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(format_size(bytes, &t), expected, "{bytes}");
        }
    }
}
