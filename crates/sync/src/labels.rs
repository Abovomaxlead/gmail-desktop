//! Label list sync: fetches the account's full label set from Gmail and
//! replaces the local label table wholesale, skipping the write (and notify) if
//! Gmail returns an empty list to avoid clobbering local state on a transient
//! empty response.

use gn_google::gmail::api_types::GmailApiLabel;
use gn_store::{LabelUpsert, Store};

use crate::{GmailApi, Notify, Result};

fn to_upsert(l: &GmailApiLabel) -> LabelUpsert {
    LabelUpsert {
        id: l.id.clone(),
        name: l.name.clone(),
        kind: l.kind,
        color: l.color.as_ref().map(|c| c.background_color.clone()),
        label_list_visibility: l.label_list_visibility,
        message_list_visibility: l.message_list_visibility,
    }
}

pub fn sync_labels(store: &Store, account_id: i64, client: &dyn GmailApi, notify: Notify<'_>) -> Result<()> {
    let labels = client.list_labels()?;
    if labels.is_empty() {
        return Ok(());
    }
    let upserts: Vec<LabelUpsert> = labels.iter().map(to_upsert).collect();
    store.replace_labels(account_id, &upserts)?;
    notify();
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gn_core::types::LabelType;
    use gn_google::GoogleResult;
    use gn_google::gmail::api_types::{GmailApiLabel, GmailLabelColor};

    use super::*;
    use crate::testutil::{account, store};

    struct Labels(Vec<GmailApiLabel>);

    impl GmailApi for Labels {
        fn list_labels(&self) -> GoogleResult<Vec<GmailApiLabel>> {
            Ok(self.0.clone())
        }
    }

    fn user_label(id: &str, name: &str) -> LabelUpsert {
        LabelUpsert {
            id: id.into(),
            name: name.into(),
            kind: LabelType::User,
            color: None,
            label_list_visibility: None,
            message_list_visibility: None,
        }
    }

    #[test]
    fn skips_replace_and_notify_when_the_client_returns_an_empty_list() {
        let s = store();
        let a = account(&s, "a@x.com");
        s.replace_labels(a, &[user_label("Label_1", "Clients")]).unwrap();
        let notified = Cell::new(false);
        sync_labels(&s, a, &Labels(vec![]), &|| notified.set(true)).unwrap();
        let ids: Vec<String> = s.list_label_rows(a).unwrap().into_iter().map(|l| l.id).collect();
        assert_eq!(ids, ["Label_1"]);
        assert!(!notified.get());
    }

    #[test]
    fn replaces_the_label_table_keeping_the_background_color() {
        let s = store();
        let a = account(&s, "a@x.com");
        s.replace_labels(a, &[user_label("Old", "Old")]).unwrap();
        let fresh = GmailApiLabel {
            id: "Label_2".into(),
            name: "Work".into(),
            kind: LabelType::User,
            color: Some(GmailLabelColor { background_color: "#4a86e8".into(), text_color: "#ffffff".into() }),
            label_list_visibility: None,
            message_list_visibility: None,
        };
        let notified = Cell::new(false);
        sync_labels(&s, a, &Labels(vec![fresh]), &|| notified.set(true)).unwrap();
        let rows = s.list_label_rows(a).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "Label_2");
        assert_eq!(rows[0].color.as_deref(), Some("#4a86e8"));
        assert!(notified.get());
    }
}
