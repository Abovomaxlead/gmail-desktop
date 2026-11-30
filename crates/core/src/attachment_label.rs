//! Attachment-count label for the reader's attachment section: the singular /
//! plural "N attachment(s)" i18n key shown above the attachment cards.

use crate::translate::Translate;

/// The i18n key (`reader.attachmentOne` / `reader.attachmentMany`) for `count`;
/// both templates interpolate `{count}`.
pub fn attachment_label_key(count: usize) -> &'static str {
    if count == 1 { "reader.attachmentOne" } else { "reader.attachmentMany" }
}

/// "N attachment(s)", localised through `t`.
pub fn attachment_label(count: usize, t: Translate) -> String {
    t(attachment_label_key(count), &[("count", &count.to_string())])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::test_en::t;

    #[test]
    fn singular_for_exactly_one() {
        assert_eq!(attachment_label(1, &t), "1 attachment");
    }

    #[test]
    fn plural_for_zero_and_many() {
        assert_eq!(attachment_label(0, &t), "0 attachments");
        assert_eq!(attachment_label(3, &t), "3 attachments");
    }
}
