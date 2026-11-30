//! Drag-and-drop payload helpers for dragging a label chip onto another
//! account (copying the label's threads). Defines the custom transfer type and
//! (de)serialises the `{accountId, labelId, labelName}` payload, validating its
//! shape on parse.

use serde::{Deserialize, Serialize};

/// Custom drag-and-drop data type carrying a [`LabelDragPayload`] as JSON.
pub const LABEL_TRANSFER_TYPE: &str = "application/x-gmail-label";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelDragPayload {
    pub account_id: i64,
    pub label_id: String,
    pub label_name: String,
}

pub fn label_drag_data(account_id: i64, label_id: &str, label_name: &str) -> String {
    serde_json::to_string(&LabelDragPayload {
        account_id,
        label_id: label_id.to_string(),
        label_name: label_name.to_string(),
    })
    .unwrap_or_default()
}

/// `None` for empty, malformed or wrongly shaped data.
pub fn parse_label_drag(data: &str) -> Option<LabelDragPayload> {
    if data.is_empty() {
        return None;
    }
    serde_json::from_str(data).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_the_stable_transfer_type() {
        assert_eq!(LABEL_TRANSFER_TYPE, "application/x-gmail-label");
    }

    #[test]
    fn round_trips_a_payload() {
        let data = label_drag_data(1, "Label_7", "Klanten");
        assert_eq!(data, r#"{"accountId":1,"labelId":"Label_7","labelName":"Klanten"}"#);
        assert_eq!(
            parse_label_drag(&data),
            Some(LabelDragPayload { account_id: 1, label_id: "Label_7".into(), label_name: "Klanten".into() })
        );
    }

    #[test]
    fn returns_none_on_malformed_data() {
        assert_eq!(parse_label_drag(""), None);
        assert_eq!(parse_label_drag("not json"), None);
        assert_eq!(parse_label_drag(r#"{"accountId":1}"#), None);
    }
}
