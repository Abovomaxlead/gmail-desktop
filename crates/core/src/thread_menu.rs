//! Builds the right-click context menu for a thread row: reply/reply-all/
//! forward, archive/trash, read toggle, importance toggle, snooze presets
//! submenu, move-to submenu, label-as submenu, mute, and search-from-sender.
//! Pure data builder over the generic `context_menu` model; composes `move_to`
//! and `snooze_presets` for their submenus. Labels are i18n keys (user label
//! names are literal text); selecting an entry yields a [`ThreadMenuAction`]
//! for the caller to execute.

use crate::address::{email_of, split_addresses};
use crate::context_menu::MenuEntry;
use crate::move_to::{MoveTarget, move_to_targets};
use crate::snooze_presets::snooze_presets;
use crate::translate::I18nText;
use crate::types::{LabelRow, LabelType, ThreadRow};

#[derive(Debug, Clone, PartialEq)]
pub enum ThreadMenuAction {
    Reply,
    ReplyAll,
    Forward,
    Archive,
    Trash,
    ToggleRead,
    SetImportant(bool),
    /// Snooze until this epoch-ms time.
    Snooze(i64),
    Move(MoveTarget),
    SetLabels { add: Vec<String>, remove: Vec<String> },
    Mute,
    SearchFromSender(String),
    /// A disabled placeholder row that does nothing when activated.
    Noop,
}

pub fn build_thread_menu(thread: &ThreadRow, labels: &[LabelRow], now: i64) -> Vec<MenuEntry<ThreadMenuAction>> {
    use ThreadMenuAction as A;
    let first = split_addresses(&thread.participants).into_iter().next().unwrap_or_else(|| thread.participants.clone());
    let email = email_of(&first);
    let users: Vec<&LabelRow> = labels.iter().filter(|l| l.kind == LabelType::User).collect();
    let important = thread.label_ids.iter().any(|l| l == "IMPORTANT");

    let label_items: Vec<MenuEntry<A>> = if users.is_empty() {
        vec![MenuEntry::Action {
            id: "nolabels".into(),
            label: I18nText::key("reader.noLabels"),
            disabled: true,
            danger: false,
            action: A::Noop,
        }]
    } else {
        users
            .iter()
            .map(|l| {
                let applied = thread.label_ids.iter().any(|x| x == &l.id);
                let ids = vec![l.id.clone()];
                let (add, remove) = if applied { (vec![], ids) } else { (ids, vec![]) };
                MenuEntry::check(format!("label.{}", l.id), I18nText::text(&l.name), applied, A::SetLabels { add, remove })
            })
            .collect()
    };

    let snooze_items: Vec<MenuEntry<A>> = snooze_presets(now)
        .iter()
        .map(|p| MenuEntry::action(format!("snooze.{}", p.id.as_str()), I18nText::key(p.label_key), A::Snooze(p.at)))
        .collect();

    let move_items: Vec<MenuEntry<A>> = move_to_targets(thread, labels)
        .into_iter()
        .map(|tgt| MenuEntry::action(format!("move.{}", tgt.id), tgt.name.clone(), A::Move(tgt)))
        .collect();

    vec![
        MenuEntry::action("reply", I18nText::key("reader.reply"), A::Reply),
        MenuEntry::action("replyAll", I18nText::key("reader.replyAll"), A::ReplyAll),
        MenuEntry::action("forward", I18nText::key("reader.forward"), A::Forward),
        MenuEntry::Separator,
        MenuEntry::action("archive", I18nText::key("toolbar.archive"), A::Archive),
        MenuEntry::danger("trash", I18nText::key("toolbar.delete"), A::Trash),
        MenuEntry::action(
            "read",
            I18nText::key(if thread.unread { "ctx.mail.markRead" } else { "ctx.mail.markUnread" }),
            A::ToggleRead,
        ),
        // Gmail's importance markers are the IMPORTANT label; the menu offers the
        // absolute state the thread is not currently in.
        MenuEntry::action(
            "important",
            I18nText::key(if important { "ctx.mail.markNotImportant" } else { "ctx.mail.markImportant" }),
            A::SetImportant(!important),
        ),
        MenuEntry::submenu("snooze", I18nText::key("threadList.snooze"), snooze_items),
        MenuEntry::Separator,
        MenuEntry::submenu("move", I18nText::key("moveTo.title"), move_items),
        MenuEntry::submenu("label", I18nText::key("ctx.mail.labelAs"), label_items),
        MenuEntry::action("mute", I18nText::key("ctx.mail.mute"), A::Mute),
        MenuEntry::Separator,
        MenuEntry::action(
            "search",
            I18nText::with("ctx.mail.searchFrom", vec![("sender", email.clone())]),
            A::SearchFromSender(email),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::test_en::t;
    use crate::types::{LabelListVisibility, MessageListVisibility};

    fn thread(unread: bool, label_ids: &[&str]) -> ThreadRow {
        ThreadRow {
            id: "t1".into(),
            snippet: String::new(),
            subject: "Hi".into(),
            participants: "easyJet <news@easyjet.com>".into(),
            last_message_at: 0,
            unread,
            label_ids: label_ids.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn labels() -> Vec<LabelRow> {
        vec![LabelRow {
            id: "L1".into(),
            name: "Work".into(),
            kind: LabelType::User,
            color: None,
            count: 0,
            unread_count: 0,
            label_list_visibility: LabelListVisibility::Show,
            message_list_visibility: MessageListVisibility::Show,
        }]
    }

    fn find<'a>(m: &'a [MenuEntry<ThreadMenuAction>], id: &str) -> &'a MenuEntry<ThreadMenuAction> {
        m.iter().find(|e| e.id() == Some(id)).unwrap_or_else(|| panic!("missing {id}"))
    }

    fn label_key(e: &MenuEntry<ThreadMenuAction>) -> &'static str {
        match e.label() {
            Some(I18nText::Key { key, .. }) => key,
            other => panic!("not a key: {other:?}"),
        }
    }

    fn action_of(e: &MenuEntry<ThreadMenuAction>) -> &ThreadMenuAction {
        match e {
            MenuEntry::Action { action, .. } | MenuEntry::Check { action, .. } => action,
            _ => panic!("not selectable"),
        }
    }

    #[test]
    fn lists_the_expected_top_level_items() {
        let m = build_thread_menu(&thread(true, &["INBOX"]), &labels(), 0);
        for id in ["reply", "replyAll", "forward", "archive", "trash", "read", "snooze", "move", "label", "mute", "search"] {
            assert!(m.iter().any(|e| e.id() == Some(id)), "{id}");
        }
    }

    #[test]
    fn read_toggle_label_follows_unread_state() {
        let unread = build_thread_menu(&thread(true, &["INBOX"]), &labels(), 0);
        assert_eq!(label_key(find(&unread, "read")), "ctx.mail.markRead");
        let read = build_thread_menu(&thread(false, &["INBOX"]), &labels(), 0);
        assert_eq!(label_key(find(&read, "read")), "ctx.mail.markUnread");
    }

    #[test]
    fn label_submenu_reflects_applied_labels_and_toggles_via_set_labels() {
        let m = build_thread_menu(&thread(true, &["INBOX", "L1"]), &labels(), 0);
        let MenuEntry::Submenu { items, .. } = find(&m, "label") else { panic!("not a submenu") };
        let MenuEntry::Check { checked, action, label, .. } = &items[0] else { panic!("not a check") };
        assert!(*checked);
        assert_eq!(label, &I18nText::text("Work"));
        assert_eq!(action, &ThreadMenuAction::SetLabels { add: vec![], remove: vec!["L1".into()] });

        let m = build_thread_menu(&thread(true, &["INBOX"]), &labels(), 0);
        let MenuEntry::Submenu { items, .. } = find(&m, "label") else { panic!("not a submenu") };
        assert_eq!(action_of(&items[0]), &ThreadMenuAction::SetLabels { add: vec!["L1".into()], remove: vec![] });
    }

    #[test]
    fn no_user_labels_shows_a_disabled_placeholder() {
        let m = build_thread_menu(&thread(true, &["INBOX"]), &[], 0);
        let MenuEntry::Submenu { items, .. } = find(&m, "label") else { panic!("not a submenu") };
        assert!(matches!(&items[0], MenuEntry::Action { id, disabled: true, .. } if id == "nolabels"));
    }

    #[test]
    fn search_from_sender_interpolates_the_sender_and_carries_the_email() {
        let m = build_thread_menu(&thread(true, &["INBOX"]), &labels(), 0);
        let search = find(&m, "search");
        assert_eq!(search.label().unwrap().resolve(&t), "Search emails from news@easyjet.com");
        assert_eq!(action_of(search), &ThreadMenuAction::SearchFromSender("news@easyjet.com".into()));
    }

    #[test]
    fn importance_offers_the_state_the_thread_is_not_in() {
        let plain = build_thread_menu(&thread(true, &["INBOX"]), &labels(), 0);
        assert_eq!(label_key(find(&plain, "important")), "ctx.mail.markImportant");
        assert_eq!(action_of(find(&plain, "important")), &ThreadMenuAction::SetImportant(true));

        let imp = build_thread_menu(&thread(true, &["INBOX", "IMPORTANT"]), &labels(), 0);
        assert_eq!(label_key(find(&imp, "important")), "ctx.mail.markNotImportant");
        assert_eq!(action_of(find(&imp, "important")), &ThreadMenuAction::SetImportant(false));
    }

    #[test]
    fn snooze_and_move_submenus_carry_their_payloads() {
        let m = build_thread_menu(&thread(true, &["INBOX"]), &labels(), 1_000);
        let MenuEntry::Submenu { items, .. } = find(&m, "snooze") else { panic!("not a submenu") };
        assert_eq!(items.iter().filter_map(|i| i.id()).collect::<Vec<_>>(), ["snooze.laterToday", "snooze.tomorrow", "snooze.nextWeek"]);
        assert!(matches!(action_of(&items[0]), ThreadMenuAction::Snooze(at) if *at == 1_000 + 3 * 60 * 60 * 1000));
        let MenuEntry::Submenu { items, .. } = find(&m, "move") else { panic!("not a submenu") };
        assert_eq!(items.iter().filter_map(|i| i.id()).collect::<Vec<_>>(), ["move.L1", "move.SPAM", "move.TRASH"]);
    }
}
