//! Cross-account label copy planning: enumerates every message id under a
//! source-account label (paged), previews how many are new vs. already copied to
//! a target account (via the transfers table), and resolves/creates the matching
//! label by name on the target account. The actual per-message copy is executed
//! by `transfer`.

use gn_core::types::{LabelCopyPreview, LabelType};
use gn_google::gmail::api_types::{GmailLabelBody, GmailLabelColor};
use gn_google::gmail::client::MessageListOptions;
use gn_store::Store;
use gn_store::transfers::{ApplyTarget, LabelDragTargets};

use crate::{GmailApi, Result};

pub fn enumerate_label_message_ids(client: &dyn GmailApi, label_id: &str) -> Result<Vec<String>> {
    let mut ids = Vec::new();
    let mut page_token: Option<String> = None;
    loop {
        let page = client.list_message_stubs(&MessageListOptions {
            label_ids: vec![label_id.to_owned()],
            max_results: Some(500),
            page_token: page_token.take(),
        })?;
        ids.extend(page.messages.into_iter().map(|m| m.id));
        match page.next_page_token {
            Some(next) => page_token = Some(next),
            None => break,
        }
    }
    Ok(ids)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelCopyPlan {
    pub total: usize,
    /// Source messages not yet in the target account — import them under the label.
    pub to_import: Vec<String>,
    /// Messages already in the target under another label — just add this one.
    pub to_apply: Vec<ApplyTarget>,
    /// Messages already sitting under the dragged label in the target — nothing to do.
    pub already_present: usize,
    /// The existing target-account label matching the dragged label's name, or
    /// `None` if it must be created.
    pub target_label_id: Option<String>,
}

fn user_label_named(store: &Store, account_id: i64, name: &str) -> Result<Option<String>> {
    Ok(store.list_label_rows(account_id)?.into_iter().find(|l| l.kind == LabelType::User && l.name == name).map(|l| l.id))
}

/// Enumerate the source label and split its messages three ways against the
/// target account: import (not there yet), apply-label (already copied under a
/// different label — just add this one), and skip (already under this label).
/// Read-only: never creates the target label (that only happens on start).
pub fn plan_label_copy(
    store: &Store,
    client: &dyn GmailApi,
    source_account_id: i64,
    target_account_id: i64,
    label_id: &str,
) -> Result<LabelCopyPlan> {
    let all = enumerate_label_message_ids(client, label_id)?;
    let label_name = store
        .list_label_rows(source_account_id)?
        .into_iter()
        .find(|l| l.id == label_id)
        .map(|l| l.name)
        .unwrap_or_default();
    let target_label_id = user_label_named(store, target_account_id, &label_name)?;
    // "" matches no label id, so when the target label does not exist yet nothing
    // counts as "already under it" — everything is import or apply.
    let LabelDragTargets { to_import, to_apply } =
        store.plan_label_targets(source_account_id, target_account_id, &all, target_label_id.as_deref().unwrap_or(""))?;
    Ok(LabelCopyPlan {
        total: all.len(),
        already_present: all.len() - to_import.len() - to_apply.len(),
        to_import,
        to_apply,
        target_label_id,
    })
}

pub fn preview_label_copy(
    store: &Store,
    client: &dyn GmailApi,
    source_account_id: i64,
    target_account_id: i64,
    label_id: &str,
) -> Result<LabelCopyPreview> {
    let plan = plan_label_copy(store, client, source_account_id, target_account_id, label_id)?;
    Ok(LabelCopyPreview {
        total: plan.total as u32,
        to_import: plan.to_import.len() as u32,
        to_apply: plan.to_apply.len() as u32,
        skipped: plan.already_present as u32,
    })
}

/// The id of the target account's user label called `label_name`, created (with
/// `color` when given) if absent. An existing label's color is left untouched.
pub fn resolve_target_label_id(
    store: &Store,
    client: &dyn GmailApi,
    target_account_id: i64,
    label_name: &str,
    color: Option<GmailLabelColor>,
) -> Result<String> {
    if let Some(existing) = user_label_named(store, target_account_id, label_name)? {
        return Ok(existing);
    }
    let created = client.create_label(&GmailLabelBody { name: label_name.to_owned(), color })?;
    Ok(created.id)
}

/// The full Gmail bg/text pair for a stored background color, ready for
/// `labels.create`; `None` when the color is not in Gmail's palette.
pub fn label_color_pair(background: Option<&str>) -> Option<GmailLabelColor> {
    gn_core::label_colors::gmail_label_color_pair(background)
        .map(|p| GmailLabelColor { background_color: p.background_color.to_owned(), text_color: p.text_color.to_owned() })
}

#[cfg(test)]
mod tests {
    use gn_core::types::TransferKind;
    use gn_google::GoogleResult;
    use gn_google::gmail::api_types::{GmailApiLabel, GmailMessageStub};
    use gn_google::gmail::client::MessageStubPage;
    use gn_store::transfers::EnqueueTransfer;
    use parking_lot::Mutex;

    use super::*;
    use crate::testutil::{account, store};

    /// Serves the given pages in order and records label creations.
    struct Fake {
        pages: Mutex<std::collections::VecDeque<MessageStubPage>>,
        created: Mutex<Vec<GmailLabelBody>>,
    }

    impl Fake {
        fn new(pages: Vec<(Vec<&str>, Option<&str>)>) -> Self {
            let pages = pages
                .into_iter()
                .map(|(ids, next)| MessageStubPage {
                    messages: ids.into_iter().map(|id| GmailMessageStub { id: id.into(), thread_id: format!("t-{id}") }).collect(),
                    next_page_token: next.map(str::to_owned),
                })
                .collect();
            Self { pages: Mutex::new(pages), created: Mutex::default() }
        }
    }

    impl GmailApi for Fake {
        fn list_message_stubs(&self, _opts: &MessageListOptions) -> GoogleResult<MessageStubPage> {
            Ok(self.pages.lock().pop_front().unwrap_or_default())
        }
        fn create_label(&self, body: &GmailLabelBody) -> GoogleResult<GmailApiLabel> {
            self.created.lock().push(body.clone());
            Ok(GmailApiLabel {
                id: "NEW_LABEL_ID".into(),
                name: body.name.clone(),
                kind: LabelType::User,
                color: None,
                label_list_visibility: None,
                message_list_visibility: None,
            })
        }
    }

    fn seed_accounts() -> Store {
        let s = store();
        account(&s, "a@x.com");
        account(&s, "b@x.com");
        s
    }

    fn insert_label(s: &Store, account_id: i64, id: &str, name: &str, color: Option<&str>) {
        s.with_conn(|c| {
            c.execute(
                "INSERT INTO labels (account_id, id, name, type, color) VALUES (?, ?, ?, 'user', ?)",
                (account_id, id, name, color),
            )
        })
        .unwrap();
    }

    fn copy(message: &str, target_label: &str, target_message: Option<&str>) -> EnqueueTransfer {
        EnqueueTransfer {
            source_account_id: 1,
            target_account_id: 2,
            message_id: message.into(),
            thread_subject: "s".into(),
            target_label_id: target_label.into(),
            unread: false,
            kind: TransferKind::Copy,
            target_message_id: target_message.map(str::to_owned),
        }
    }

    fn mark_all_done(s: &Store) {
        s.with_conn(|c| c.execute("UPDATE transfers SET state='done'", [])).unwrap();
    }

    #[test]
    fn enumerate_follows_next_page_token_across_pages() {
        let client = Fake::new(vec![(vec!["m1", "m2"], Some("P2")), (vec!["m3"], None)]);
        assert_eq!(enumerate_label_message_ids(&client, "L").unwrap(), ["m1", "m2", "m3"]);
    }

    #[test]
    fn preview_counts_import_apply_label_and_skipped_against_the_target_account() {
        let s = seed_accounts();
        // Dragged source label 'SRC' is named 'Werk'; the target already has a 'Werk'
        // label (Y) with m1 under it, plus m2 copied earlier under another label (X).
        insert_label(&s, 1, "SRC", "Werk", None);
        insert_label(&s, 2, "Y", "Werk", None);
        insert_label(&s, 2, "X", "Other", None);
        s.enqueue_transfers(&[copy("m1", "Y", None), copy("m2", "X", None)]).unwrap();
        mark_all_done(&s);
        let client = Fake::new(vec![(vec!["m1", "m2", "m3"], None)]);
        // m3 is new -> import; m2 sits under another label -> apply Werk; m1 already under Werk -> skip.
        let preview = preview_label_copy(&s, &client, 1, 2, "SRC").unwrap();
        assert_eq!(preview, LabelCopyPreview { total: 3, to_import: 1, to_apply: 1, skipped: 1 });
    }

    #[test]
    fn plan_imports_a_newly_added_mail_and_skips_ones_already_under_the_label() {
        let s = seed_accounts();
        insert_label(&s, 1, "SRC", "Werk", None);
        insert_label(&s, 2, "Y", "Werk", None);
        s.enqueue_transfers(&["m1", "m2", "m3"].map(|m| copy(m, "Y", None))).unwrap();
        mark_all_done(&s);
        let client = Fake::new(vec![(vec!["m1", "m2", "m3", "m4"], None)]);
        let plan = plan_label_copy(&s, &client, 1, 2, "SRC").unwrap();
        assert_eq!(plan.total, 4);
        assert_eq!(plan.to_import, ["m4"]);
        assert!(plan.to_apply.is_empty());
        assert_eq!(plan.already_present, 3);
        assert_eq!(plan.target_label_id.as_deref(), Some("Y"));
    }

    #[test]
    fn plan_adds_the_dragged_label_to_a_mail_already_in_the_mailbox_under_another_label() {
        let s = seed_accounts();
        insert_label(&s, 1, "SRC", "Werk", None);
        insert_label(&s, 2, "Y", "Werk", None);
        insert_label(&s, 2, "X", "Other", None);
        s.enqueue_transfers(&[copy("m1", "X", Some("tgt-m1"))]).unwrap();
        mark_all_done(&s);
        let client = Fake::new(vec![(vec!["m1", "m2"], None)]);
        let plan = plan_label_copy(&s, &client, 1, 2, "SRC").unwrap();
        assert_eq!(plan.to_apply, [ApplyTarget { message_id: "m1".into(), target_message_id: Some("tgt-m1".into()) }]);
        assert_eq!(plan.to_import, ["m2"]);
        assert_eq!(plan.target_label_id.as_deref(), Some("Y"));
    }

    #[test]
    fn plan_relabels_an_existing_copy_when_the_target_label_was_renamed() {
        let s = seed_accounts();
        insert_label(&s, 1, "SRC", "Werk", None);
        // First copy landed under a label since renamed away from 'Werk'.
        insert_label(&s, 2, "L1", "Werk-archief", None);
        s.enqueue_transfers(&[copy("m1", "L1", Some("tgt-m1"))]).unwrap();
        mark_all_done(&s);
        let client = Fake::new(vec![(vec!["m1", "m2"], None)]);
        let plan = plan_label_copy(&s, &client, 1, 2, "SRC").unwrap();
        assert_eq!(plan.target_label_id, None); // no live target label named 'Werk'
        assert_eq!(plan.to_apply, [ApplyTarget { message_id: "m1".into(), target_message_id: Some("tgt-m1".into()) }]);
        assert_eq!(plan.to_import, ["m2"]);
    }

    #[test]
    fn resolve_reuses_an_existing_same_named_user_label() {
        let s = seed_accounts();
        insert_label(&s, 2, "Label_9", "Klanten", None);
        let client = Fake::new(vec![]);
        assert_eq!(resolve_target_label_id(&s, &client, 2, "Klanten", None).unwrap(), "Label_9");
        assert!(client.created.lock().is_empty());
    }

    #[test]
    fn resolve_creates_the_label_when_absent() {
        let s = seed_accounts();
        let client = Fake::new(vec![]);
        assert_eq!(resolve_target_label_id(&s, &client, 2, "Klanten", None).unwrap(), "NEW_LABEL_ID");
        assert_eq!(*client.created.lock(), [GmailLabelBody { name: "Klanten".into(), color: None }]);
    }

    #[test]
    fn resolve_creates_the_label_with_the_given_color() {
        let s = seed_accounts();
        let client = Fake::new(vec![]);
        let color = label_color_pair(Some("#4a86e8"));
        assert!(color.is_some());
        resolve_target_label_id(&s, &client, 2, "Klanten", color).unwrap();
        assert_eq!(
            *client.created.lock(),
            [GmailLabelBody {
                name: "Klanten".into(),
                color: Some(GmailLabelColor { background_color: "#4a86e8".into(), text_color: "#ffffff".into() })
            }]
        );
    }

    #[test]
    fn resolve_leaves_an_existing_label_s_color_untouched_even_when_a_color_is_passed() {
        let s = seed_accounts();
        insert_label(&s, 2, "Label_9", "Klanten", Some("#fb4c2f"));
        let client = Fake::new(vec![]);
        let id = resolve_target_label_id(&s, &client, 2, "Klanten", label_color_pair(Some("#4a86e8"))).unwrap();
        assert_eq!(id, "Label_9");
        assert!(client.created.lock().is_empty());
    }

    #[test]
    fn label_color_pair_is_none_outside_the_palette() {
        assert_eq!(label_color_pair(Some("#123456")), None);
        assert_eq!(label_color_pair(None), None);
    }
}
