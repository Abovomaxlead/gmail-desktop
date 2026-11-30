//! The Inbox tab: conversations per page, the auto-load-images switch and the per-account notification
//! controls (mute, unread badge, sound with a preview button). Look-and-layout choices live on the
//! Appearance tab; the undo-send window on the General tab.

use gn_core::AccountRow;
use gn_core::settings::PageSize;
use gn_core::sound::NotifySoundId;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::primitives::*;
use super::server::{account_action, current_settings, patch_accounts, setting};
use crate::app::MailApp;
use crate::i18n::t;
use crate::theme::{pal, u};
use crate::views::widgets::tooltip;

pub struct InboxPanel {
    app: Entity<MailApp>,
    select: SelectState,
    _observe: Subscription,
}

impl InboxPanel {
    pub fn new(app: Entity<MailApp>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&app, |_, _, cx| cx.notify());
        Self { app, select: SelectState::default(), _observe }
    }

    fn edit_account(&mut self, id: i64, cx: &mut Context<Self>, f: impl FnOnce(&mut AccountRow) + 'static) {
        patch_accounts(&self.app, cx, move |a| {
            if let Some(acc) = a.iter_mut().find(|x| x.id == id) {
                f(acc);
            }
        });
    }

    fn set_muted(&mut self, id: i64, muted: bool, cx: &mut Context<Self>) {
        self.edit_account(id, cx, move |a| a.notifications_muted = muted);
        account_action(&self.app, cx, move |b| b.set_muted(id, muted));
    }

    fn set_badge(&mut self, id: i64, enabled: bool, cx: &mut Context<Self>) {
        self.edit_account(id, cx, move |a| a.badge_enabled = enabled);
        account_action(&self.app, cx, move |b| b.set_account_badge_enabled(id, enabled));
    }

    fn set_sound(&mut self, id: i64, sound: NotifySoundId, cx: &mut Context<Self>) {
        self.edit_account(id, cx, move |a| a.notify_sound = sound);
        account_action(&self.app, cx, move |b| b.set_notify_sound(id, sound));
    }
}

impl SelectHost for InboxPanel {
    fn select_state(&mut self) -> &mut SelectState {
        &mut self.select
    }
}

impl Render for InboxPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.select.begin_frame();
        let p = pal(cx);
        let s = current_settings(&self.app, cx);
        let app = self.app.clone();
        let accounts = self.app.read(cx).accounts().to_vec();

        let page_size = select(
            "page-size",
            self.select.is_open("page-size"),
            s.page_size.value().to_string(),
            PageSize::ALL.iter().map(|&n| Choice::new(n.value().to_string(), s.page_size == n, setting(&app, move |s| s.page_size = n))).collect(),
            true,
            p,
            cx,
        );
        let auto_images = toggle("auto-load-images", s.auto_load_images, false, p)
            .on_click(on_click_handler(setting::<Self>(&app, |s| s.auto_load_images = !s.auto_load_images), cx));

        let account_rows = accounts.into_iter().map(|a| {
            let id = a.id;
            let sound_id = SharedString::from(format!("sound-{id}"));
            let sound = select(
                sound_id.clone(),
                self.select.is_open(&sound_id),
                t(&format!("sound.{}", a.notify_sound.as_str())),
                NotifySoundId::ALL
                    .iter()
                    .map(|&n| Choice::new(t(&format!("sound.{}", n.as_str())), a.notify_sound == n, handler(move |this: &mut Self, _, cx| this.set_sound(id, n, cx))))
                    .collect(),
                true,
                p,
                cx,
            );
            let silent = a.notify_sound == NotifySoundId::None;
            let preview_sound = a.notify_sound;
            let preview = div()
                .id(SharedString::from(format!("sound-preview-{id}")))
                .flex_none()
                .px(u(10.0))
                .py(u(6.0))
                .rounded(u(8.0))
                .border_1()
                .border_color(p.hairline_strong)
                .bg(p.surface)
                .text_size(u(13.0))
                .text_color(if silent { p.text2 } else { p.text1 })
                .when(!silent, |d| d.cursor_pointer().hover(move |s| s.bg(p.accent_soft)))
                .tooltip(tooltip(t("inbox.soundPreview")))
                .child("▶")
                .on_click(move |_, _, _| crate::os::sound::play_sound(preview_sound));
            let labelled = |label: String, check: Stateful<Div>| div().flex().flex_row().items_center().gap(u(8.0)).text_size(u(13.0)).text_color(p.text2).child(label).child(check);
            let check = |key: &'static str, on: bool, set: fn(&mut Self, i64, bool, &mut Context<Self>), cx: &mut Context<Self>| {
                div()
                    .id(SharedString::from(format!("{key}-{id}")))
                    .cursor_pointer()
                    .child(crate::views::widgets::checkbox(if on { crate::views::widgets::CheckState::Checked } else { crate::views::widgets::CheckState::Unchecked }, p))
                    .on_click(cx.listener(move |this, _, _, cx| set(this, id, !on, cx)))
            };
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(u(16.0))
                .py(u(14.0))
                .border_t_1()
                .border_color(p.hairline)
                .child(
                    div()
                        .min_w_0()
                        .child(div().text_size(u(14.0)).text_color(p.text1).child(name_from_email(&a.email).to_string()))
                        .child(div().truncate().text_size(u(13.0)).text_color(p.text2).child(a.email.clone())),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_none()
                        .items_center()
                        .gap(u(16.0))
                        .child(labelled(t("inbox.mute"), check("mute", a.notifications_muted, Self::set_muted, cx)))
                        .child(labelled(t("inbox.badge"), check("badge", a.badge_enabled, Self::set_badge, cx)))
                        .child(div().flex().flex_row().items_center().gap(u(6.0)).child(sound).child(preview)),
                )
        });

        div()
            .flex()
            .flex_col()
            .gap(u(4.0))
            .child(heading(t("inbox.heading"), p))
            .child(row(t("inbox.pageSize.title"), t("inbox.pageSize.desc"), page_size, false, p))
            .child(row(t("inbox.autoLoadImages.title"), t("inbox.autoLoadImages.desc"), auto_images, false, p))
            .child(heading(t("inbox.notificationsByAccount"), p))
            .children(account_rows)
    }
}
