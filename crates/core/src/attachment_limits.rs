//! Gmail's outgoing message size limit and the arithmetic around it: how many
//! bytes a set of compose attachments really is (they are held base64-encoded,
//! so the encoded length overstates it by a third), and whether adding more
//! would push the message past what Gmail accepts. Used by the composer to
//! refuse an oversized attachment while the draft is still open.

use crate::types::ComposeAttachment;

/// Gmail refuses messages over 25 MB. The value counts the attachment payload,
/// which dominates; body text is negligible against a 25 MB budget.
pub const MAX_MESSAGE_BYTES: u64 = 25 * 1024 * 1024;

/// Decoded byte length of a base64 payload, without decoding it: every 4
/// characters carry 3 bytes, minus one per '=' of padding.
pub fn base64_bytes(b64: &str) -> u64 {
    let len = b64.len() as u64;
    if len == 0 {
        return 0;
    }
    let padding = if b64.ends_with("==") {
        2
    } else if b64.ends_with('=') {
        1
    } else {
        0
    };
    (len * 3 / 4).saturating_sub(padding)
}

pub fn total_attachment_bytes(attachments: &[ComposeAttachment]) -> u64 {
    attachments.iter().map(|a| base64_bytes(&a.content_base64)).sum()
}

/// Bytes still available before the message would be rejected. Never negative,
/// so a caller can format it without special-casing an already-oversized draft.
pub fn remaining_bytes(attachments: &[ComposeAttachment]) -> u64 {
    MAX_MESSAGE_BYTES.saturating_sub(total_attachment_bytes(attachments))
}

/// Would adding `incoming` (raw file sizes in bytes, straight from the files)
/// push the draft past Gmail's limit? Checked before reading the files, so a
/// 300 MB video is refused without being base64-encoded into memory first.
pub fn would_exceed_limit(current: &[ComposeAttachment], incoming: &[u64]) -> bool {
    let addition: u64 = incoming.iter().sum();
    total_attachment_bytes(current) + addition > MAX_MESSAGE_BYTES
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A base64 payload with the given decoded byte length (content irrelevant).
    fn encoded(bytes: u64) -> String {
        let padding = ((3 - bytes % 3) % 3) as usize;
        let chars = (bytes.div_ceil(3) * 4) as usize;
        format!("{}{}", "A".repeat(chars - padding), "=".repeat(padding))
    }

    fn payload(bytes: u64) -> ComposeAttachment {
        ComposeAttachment { filename: "f".into(), mime_type: "x/y".into(), content_base64: encoded(bytes) }
    }

    #[test]
    fn base64_bytes_zero_for_empty() {
        assert_eq!(base64_bytes(""), 0);
    }

    #[test]
    fn base64_bytes_matches_decoded_length_across_padding_cases() {
        for n in [1, 2, 3, 4, 5, 100, 1023, 4096] {
            assert_eq!(base64_bytes(&encoded(n)), n);
        }
    }

    #[test]
    fn base64_bytes_does_not_mistake_encoded_length_for_byte_count() {
        let b64 = encoded(3000);
        assert!(b64.len() > 3000);
        assert_eq!(base64_bytes(&b64), 3000);
    }

    #[test]
    fn total_sums_decoded_sizes() {
        assert_eq!(total_attachment_bytes(&[]), 0);
        assert_eq!(total_attachment_bytes(&[payload(1000), payload(2500)]), 3500);
    }

    #[test]
    fn remaining_is_whole_budget_and_never_negative() {
        assert_eq!(remaining_bytes(&[]), MAX_MESSAGE_BYTES);
        assert_eq!(remaining_bytes(&[payload(MAX_MESSAGE_BYTES + 1000)]), 0);
    }

    #[test]
    fn would_exceed_limit_boundaries() {
        assert!(!would_exceed_limit(&[], &[1024]));
        assert!(!would_exceed_limit(&[], &[MAX_MESSAGE_BYTES]));
        assert!(would_exceed_limit(&[], &[MAX_MESSAGE_BYTES + 1]));
        assert!(!would_exceed_limit(&[payload(1000)], &[]));
    }

    #[test]
    fn would_exceed_limit_counts_what_the_draft_already_carries() {
        let half = MAX_MESSAGE_BYTES / 2;
        assert!(!would_exceed_limit(&[payload(half)], &[half]));
        assert!(would_exceed_limit(&[payload(half)], &[half + 2]));
    }

    #[test]
    fn would_exceed_limit_sums_a_multi_file_drop() {
        let third = MAX_MESSAGE_BYTES / 3;
        assert!(would_exceed_limit(&[], &[third, third, third + 10]));
    }
}
