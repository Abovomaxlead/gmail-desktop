//! The thread and label context menus and the `l` label picker: builds the entry lists with
//! `gn_core::thread_menu` / `label_menu`, shows them in the generic [`ContextMenu`], and maps the
//! chosen action onto `MailApp` commands and label mutations.

use gn_core::context_menu::MenuEntry;
use gn_core::label_menu::{LabelMenuAction, build_label_menu};
use gn_core::thread_menu::{ThreadMenuAction, build_thread_menu};
use gn_core::translate::I18nText;
use gn_core::{LabelRow, LabelType, ThreadRow};
use gpui_kit::*;

use super::ctx_menu::ContextMenu;
use super::{Host, label_ops};
use crate::i18n::{t, t_args, translate};

impl Host {
    pub(super) fn open_thread_menu(&mut self, thread: ThreadRow, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let labels = self.app.read(cx).labels().to_vec();
        let items = build_thread_menu(&thread, &labels, chrono::Local::now().timestamp_millis());
        self.open_thread_actions(thread, items, position, window, cx);
    }

    fn open_thread_actions(
        &mut self,
        thread: ThreadRow,
        items: Vec<MenuEntry<ThreadMenuAction>>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = cx.new(|_| ContextMenu::new(items, position));
        self.open(
            menu,
            move |this, action: &ThreadMenuAction, window, cx| this.run_thread_action(&thread, action.clone(), window, cx),
            window,
            cx,
        );
    }

    fn run_thread_action(&mut self, thread: &ThreadRow, action: ThreadMenuAction, window: &mut Window, cx: &mut Context<Self>) {
        use ThreadMenuAction as A;
        let id = thread.id.clone();
        match action {
            A::Reply => self.app.update(cx, |app, cx| app.reply_thread(&id, false, cx)),
            A::ReplyAll => self.app.update(cx, |app, cx| app.reply_thread(&id, true, cx)),
            A::Forward => self.app.update(cx, |app, cx| app.forward_thread(&id, cx)),
            A::Archive => self.app.update(cx, |app, cx| app.archive_thread(&id, cx)),
            A::Trash => self.app.update(cx, |app, cx| app.trash_thread(&id, cx)),
            A::ToggleRead => self.app.update(cx, |app, cx| app.toggle_read(&id, cx)),
            A::SetImportant(important) => self.app.update(cx, |app, cx| app.set_important(&id, important, cx)),
            A::Snooze(at) => self.app.update(cx, |app, cx| app.snooze_thread(&id, at, cx)),
            A::Move(target) => {
                let name = target.name.resolve(&translate);
                self.app.update(cx, |app, cx| app.move_thread(&id, &target.id, &name, cx));
            }
            A::SetLabels { add, remove } => self.app.update(cx, |app, cx| app.set_thread_labels(&id, add, remove, cx)),
            A::Mute => self.app.update(cx, |app, cx| app.mute_thread(&id, cx)),
            A::SearchFromSender(email) => {
                let query = format!("from:{email}");
                self.search.update(cx, |s, cx| s.submit(&query, window, cx));
            }
            A::Noop => {}
        }
    }

    /// The `l` shortcut: toggles user labels on the open thread. Mirrors the reader's labels menu.
    pub(super) fn open_label_picker(&mut self, thread: ThreadRow, window: &mut Window, cx: &mut Context<Self>) {
        let labels = self.app.read(cx).labels().to_vec();
        let users: Vec<&LabelRow> = labels.iter().filter(|l| l.kind == LabelType::User).collect();
        let items: Vec<MenuEntry<ThreadMenuAction>> = if users.is_empty() {
            vec![MenuEntry::Action {
                id: "nolabels".into(),
                label: I18nText::key("reader.noLabels"),
                disabled: true,
                danger: false,
                action: ThreadMenuAction::Noop,
            }]
        } else {
            users
                .iter()
                .map(|l| {
                    let applied = thread.label_ids.iter().any(|x| x == &l.id);
                    let ids = vec![l.id.clone()];
                    let (add, remove) = if applied { (vec![], ids) } else { (ids, vec![]) };
                    MenuEntry::check(format!("label.{}", l.id), I18nText::text(&l.name), applied, ThreadMenuAction::SetLabels { add, remove })
                })
                .collect()
        };
        let view = window.viewport_size();
        let position = point(view.width - px(300.0), px(150.0));
        self.open_thread_actions(thread, items, position, window, cx);
    }

    pub(super) fn open_label_menu(&mut self, account_id: i64, label: LabelRow, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let accounts = self.app.read(cx).accounts().to_vec();
        let items = build_label_menu(&label, &accounts, account_id);
        let menu = cx.new(|_| ContextMenu::new(items, position));
        self.open(
            menu,
            move |this, action: &LabelMenuAction, window, cx| this.run_label_action(account_id, &label, action.clone(), window, cx),
            window,
            cx,
        );
    }

    fn run_label_action(&mut self, account_id: i64, label: &LabelRow, action: LabelMenuAction, window: &mut Window, cx: &mut Context<Self>) {
        let app = self.app.downgrade();
        match action {
            LabelMenuAction::SetColor { bg, text } => label_ops::set_color(&app, cx, label, bg.zip(text)),
            LabelMenuAction::SetListVisibility(v) => label_ops::set_visibility(&app, cx, label, v, label.message_list_visibility),
            LabelMenuAction::SetMessageVisibility(v) => label_ops::set_visibility(&app, cx, label, label.label_list_visibility, v),
            LabelMenuAction::Rename => {
                let label = label.clone();
                let initial = label.name.clone();
                self.prompt(
                    t("labels.renamePrompt"),
                    &initial,
                    move |this, name, _, cx| {
                        if !name.trim().is_empty() {
                            label_ops::rename(&this.app.downgrade(), cx, &label, name.trim());
                        }
                    },
                    window,
                    cx,
                );
            }
            LabelMenuAction::AddSublabel(parent) => {
                self.prompt(
                    t("ctx.label.sublabelPrompt"),
                    "",
                    move |this, name, _, cx| {
                        if !name.trim().is_empty() {
                            label_ops::create(&this.app.downgrade(), cx, format!("{parent}/{}", name.trim()), None);
                        }
                    },
                    window,
                    cx,
                );
            }
            LabelMenuAction::Remove => {
                let id = label.id.clone();
                self.confirm(
                    t_args("labels.deleteConfirm", &[("name", &label.name)]),
                    true,
                    move |this, _, cx| label_ops::delete(&this.app.downgrade(), cx, id.clone()),
                    window,
                    cx,
                );
            }
            LabelMenuAction::Share(target) => {
                let payload = super::drag::LabelDrag { account_id, label_id: label.id.clone(), label_name: label.name.clone() };
                self.copy_label(target, payload, window, cx);
            }
        }
    }
}
