//! Builds the right-click context menu for a label in the sidebar: colour picker
//! submenu, label-list/message-list visibility toggles, edit/delete/add-sublabel
//! actions, and (when other accounts exist) a "share to account" submenu. Pure
//! data builder over the generic `context_menu` model; labels are i18n keys and
//! selecting an entry yields a [`LabelMenuAction`] for the caller to execute.

use crate::context_menu::MenuEntry;
use crate::label_color_names::label_color_name;
use crate::label_colors::GMAIL_LABEL_COLORS;
use crate::translate::I18nText;
use crate::types::{AccountRow, LabelListVisibility, LabelRow, MessageListVisibility};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelMenuAction {
    /// `None`/`None` clears the colour.
    SetColor { bg: Option<String>, text: Option<String> },
    SetListVisibility(LabelListVisibility),
    SetMessageVisibility(MessageListVisibility),
    Rename,
    /// Create a sublabel under the given parent label name.
    AddSublabel(String),
    Remove,
    /// Share the label to the account with this id.
    Share(i64),
}

pub fn build_label_menu(label: &LabelRow, accounts: &[AccountRow], current_account_id: i64) -> Vec<MenuEntry<LabelMenuAction>> {
    use LabelMenuAction as A;
    let others: Vec<&AccountRow> = accounts.iter().filter(|a| a.id != current_account_id).collect();

    let mut color_items: Vec<MenuEntry<A>> =
        vec![MenuEntry::action("color.none", I18nText::key("labels.none"), A::SetColor { bg: None, text: None })];
    color_items.extend(GMAIL_LABEL_COLORS.iter().map(|c| MenuEntry::Check {
        id: format!("color.{}", c.bg),
        label: label_color_name(c.bg),
        checked: label.color.as_deref() == Some(c.bg),
        swatch: Some(c.bg.to_string()),
        disabled: false,
        action: A::SetColor { bg: Some(c.bg.to_string()), text: Some(c.text.to_string()) },
    }));

    let list = label.label_list_visibility;
    let msg = label.message_list_visibility;
    let mut entries = vec![
        MenuEntry::submenu("color", I18nText::key("ctx.label.color"), color_items),
        MenuEntry::Separator,
        MenuEntry::header("h.list", I18nText::key("ctx.label.inLabelList")),
        MenuEntry::check(
            "list.labelShow",
            I18nText::key("ctx.label.show"),
            list == LabelListVisibility::Show,
            A::SetListVisibility(LabelListVisibility::Show),
        ),
        MenuEntry::check(
            "list.labelShowIfUnread",
            I18nText::key("ctx.label.showIfUnread"),
            list == LabelListVisibility::ShowIfUnread,
            A::SetListVisibility(LabelListVisibility::ShowIfUnread),
        ),
        MenuEntry::check(
            "list.labelHide",
            I18nText::key("ctx.label.hide"),
            list == LabelListVisibility::Hide,
            A::SetListVisibility(LabelListVisibility::Hide),
        ),
        MenuEntry::header("h.msg", I18nText::key("ctx.label.inMessageList")),
        MenuEntry::check(
            "msg.show",
            I18nText::key("ctx.label.show"),
            msg == MessageListVisibility::Show,
            A::SetMessageVisibility(MessageListVisibility::Show),
        ),
        MenuEntry::check(
            "msg.hide",
            I18nText::key("ctx.label.hide"),
            msg == MessageListVisibility::Hide,
            A::SetMessageVisibility(MessageListVisibility::Hide),
        ),
        MenuEntry::Separator,
        MenuEntry::action("edit", I18nText::key("ctx.label.edit"), A::Rename),
        MenuEntry::danger("delete", I18nText::key("ctx.label.delete"), A::Remove),
        MenuEntry::action("sublabel", I18nText::key("ctx.label.addSublabel"), A::AddSublabel(label.name.clone())),
    ];

    if !others.is_empty() {
        entries.push(MenuEntry::Separator);
        entries.push(MenuEntry::submenu(
            "share",
            I18nText::key("ctx.label.share"),
            others
                .iter()
                .map(|acc| MenuEntry::action(format!("share.{}", acc.id), I18nText::text(&acc.email), A::Share(acc.id)))
                .collect(),
        ));
    }

    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::test_en::t;
    use crate::types::{ConnectionState, LabelType};

    fn label() -> LabelRow {
        LabelRow {
            id: "L1".into(),
            name: "Work".into(),
            kind: LabelType::User,
            color: None,
            count: 3,
            unread_count: 1,
            label_list_visibility: LabelListVisibility::Show,
            message_list_visibility: MessageListVisibility::Show,
        }
    }

    fn acct(id: i64, email: &str) -> AccountRow {
        AccountRow {
            id,
            email: email.into(),
            connection_state: ConnectionState::Connected,
            notifications_muted: false,
            color: None,
            badge_enabled: true,
            notify_sound: Default::default(),
        }
    }

    fn accounts() -> Vec<AccountRow> {
        vec![acct(1, "me@x.nl"), acct(2, "other@x.nl")]
    }

    type Menu = Vec<MenuEntry<LabelMenuAction>>;

    fn find<'a>(m: &'a Menu, id: &str) -> Option<&'a MenuEntry<LabelMenuAction>> {
        m.iter().find(|e| e.id() == Some(id))
    }

    #[test]
    fn includes_color_both_visibility_groups_edit_delete_sublabel_and_share() {
        let m = build_label_menu(&label(), &accounts(), 1);
        for id in [
            "color", "list.labelShow", "list.labelShowIfUnread", "list.labelHide", "msg.show", "msg.hide", "edit", "delete",
            "sublabel", "share",
        ] {
            assert!(find(&m, id).is_some(), "{id}");
        }
    }

    #[test]
    fn marks_the_current_list_visibility_radio_as_checked() {
        let m = build_label_menu(&label(), &accounts(), 1);
        assert!(matches!(find(&m, "list.labelShow"), Some(MenuEntry::Check { checked: true, .. })));
        assert!(matches!(find(&m, "list.labelHide"), Some(MenuEntry::Check { checked: false, .. })));
    }

    #[test]
    fn selecting_a_list_visibility_radio_carries_that_value() {
        let m = build_label_menu(&label(), &accounts(), 1);
        let Some(MenuEntry::Check { action, .. }) = find(&m, "list.labelHide") else { panic!("missing") };
        assert_eq!(action, &LabelMenuAction::SetListVisibility(LabelListVisibility::Hide));
    }

    #[test]
    fn share_submenu_lists_only_other_accounts() {
        let m = build_label_menu(&label(), &accounts(), 1);
        let Some(MenuEntry::Submenu { items, .. }) = find(&m, "share") else { panic!("missing") };
        assert_eq!(items.len(), 1);
        let MenuEntry::Action { action, label, .. } = &items[0] else { panic!("not an action") };
        assert_eq!(action, &LabelMenuAction::Share(2));
        assert_eq!(label, &I18nText::text("other@x.nl"));
    }

    #[test]
    fn omits_share_with_only_one_account() {
        let m = build_label_menu(&label(), &[acct(1, "me@x.nl")], 1);
        assert!(find(&m, "share").is_none());
    }

    #[test]
    fn add_sublabel_carries_the_parent_name() {
        let m = build_label_menu(&label(), &accounts(), 1);
        let Some(MenuEntry::Action { action, .. }) = find(&m, "sublabel") else { panic!("missing") };
        assert_eq!(action, &LabelMenuAction::AddSublabel("Work".into()));
    }

    #[test]
    fn color_items_carry_a_swatch_and_a_readable_name() {
        let m = build_label_menu(&label(), &accounts(), 1);
        let Some(MenuEntry::Submenu { items, .. }) = find(&m, "color") else { panic!("missing") };
        for c in GMAIL_LABEL_COLORS {
            let id = format!("color.{}", c.bg);
            let item = items.iter().find(|i| i.id() == Some(id.as_str())).expect("color item");
            let MenuEntry::Check { swatch, label, action, .. } = item else { panic!("not a check") };
            assert_eq!(swatch.as_deref(), Some(c.bg));
            let name = label.resolve(&t);
            assert_ne!(name, c.bg);
            assert!(!name.is_empty());
            assert_eq!(action, &LabelMenuAction::SetColor { bg: Some(c.bg.into()), text: Some(c.text.into()) });
        }
    }

    #[test]
    fn current_color_is_checked_and_clear_color_has_no_swatch() {
        let colored = LabelRow { color: Some("#4a86e8".into()), ..label() };
        let m = build_label_menu(&colored, &accounts(), 1);
        let Some(MenuEntry::Submenu { items, .. }) = find(&m, "color") else { panic!("missing") };
        assert!(items.iter().any(|i| matches!(i, MenuEntry::Check { id, checked: true, .. } if id == "color.#4a86e8")));
        let none = items.iter().find(|i| i.id() == Some("color.none")).unwrap();
        assert!(matches!(none, MenuEntry::Action { action: LabelMenuAction::SetColor { bg: None, text: None }, .. }));
    }
}
