//! Base64 helpers with Node's lenient decoding semantics: both alphabets
//! accepted, padding optional, whitespace and stray characters ignored. Gmail
//! hands out base64url (sometimes padded); user attachments arrive as base64.

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};

/// Decode base64 or base64url, ignoring padding, whitespace and any character
/// outside the alphabets. Never fails: undecodable trailing garbage is dropped.
pub fn decode_lenient(s: &str) -> Vec<u8> {
    let mut clean: Vec<u8> = s
        .bytes()
        .filter_map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'+' | b'/' => Some(b),
            b'-' => Some(b'+'),
            b'_' => Some(b'/'),
            _ => None,
        })
        .collect();
    // A single leftover character cannot encode a byte; Node drops it as well.
    if clean.len() % 4 == 1 {
        clean.pop();
    }
    // Non-canonical trailing bits are tolerated by decoding through a permissive engine.
    let engine = base64::engine::GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent),
    );
    engine.decode(&clean).unwrap_or_default()
}

/// Decode base64url (Gmail `body.data`, `raw`) into a UTF-8 string, lossily.
pub fn decode_base64url_string(s: &str) -> String {
    String::from_utf8_lossy(&decode_lenient(s)).into_owned()
}

/// base64url without padding (the Gmail `raw` field encoding).
pub fn encode_base64url(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Standard base64 with padding.
pub fn encode_base64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_both_alphabets_with_and_without_padding() {
        assert_eq!(decode_lenient("aGk"), b"hi");
        assert_eq!(decode_lenient("aGk="), b"hi");
        assert_eq!(decode_lenient("-_8"), vec![0xfb, 0xff]);
        assert_eq!(decode_lenient("+/8="), vec![0xfb, 0xff]);
        assert_eq!(decode_lenient("aG\r\nk"), b"hi");
    }

    #[test]
    fn utf8_round_trips() {
        let enc = encode_base64url("héllo ✓".as_bytes());
        assert!(!enc.contains(['+', '/', '=']));
        assert_eq!(decode_base64url_string(&enc), "héllo ✓");
    }
}
