//! The Accounts tab: one row per connected account with an avatar colour picker, a remove button
//! (confirmed inline) and reordering — drag the grip handle with the mouse, or focus it and press
//! ArrowUp/ArrowDown. Reordering starts from the grip only, so it never conflicts with the row's other
//! controls.

use gn_core::AccountRow;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::primitives::*;
use super::server::{account_action, patch_accounts};
use crate::app::MailApp;
use crate::i18n::{t, t_args};
use crate::icon_data as ic;
use crate::theme::{Palette, pal, u};
use crate::views::widgets::{icon, tooltip};

/// Drag payload of a row grip.
#[derive(Clone)]
struct DragAccount {
    index: usize,
    email: String,
}

/// The floating copy of the row shown while dragging.
struct DragGhost {
    email: String,
    p: Palette,
}

impl Render for DragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.p;
        div()
            .px(u(16.0))
            .py(u(10.0))
            .rounded(u(10.0))
            .border_1()
            .border_color(p.hairline_strong)
            .bg(p.surface)
            .shadow_md()
            .text_size(u(13.0))
            .text_color(p.text1)
            .child(self.email.clone())
    }
}

pub struct AccountsPanel {
    app: Entity<MailApp>,
    grips: Vec<FocusHandle>,
    /// Account whose removal awaits the inline confirmation.
    confirm_remove: Option<i64>,
    _observe: Subscription,
}

impl AccountsPanel {
    pub fn new(app: Entity<MailApp>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&app, |_, _, cx| cx.notify());
        Self { app, grips: Vec::new(), confirm_remove: None, _observe }
    }

    fn accounts(&self, cx: &App) -> Vec<AccountRow> {
        self.app.read(cx).accounts().to_vec()
    }

    fn set_color(&mut self, id: i64, color: Option<String>, cx: &mut Context<Self>) {
        let c = color.clone();
        patch_accounts(&self.app, cx, move |a| {
            if let Some(acc) = a.iter_mut().find(|x| x.id == id) {
                acc.color = c;
            }
        });
        account_action(&self.app, cx, move |b| b.set_account_color(id, color));
    }

    fn remove(&mut self, id: i64, cx: &mut Context<Self>) {
        self.confirm_remove = None;
        account_action(&self.app, cx, move |b| b.remove_account(id));
        cx.notify();
    }

    /// Moves the account at `from` to position `to` and persists the order.
    fn commit(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let mut ids: Vec<i64> = self.accounts(cx).iter().map(|a| a.id).collect();
        if from == to || from >= ids.len() || to >= ids.len() {
            return;
        }
        let moved = ids.remove(from);
        ids.insert(to, moved);
        let order = ids.clone();
        patch_accounts(&self.app, cx, move |accounts| {
            accounts.sort_by_key(|a| order.iter().position(|id| *id == a.id).unwrap_or(usize::MAX));
        });
        account_action(&self.app, cx, move |b| b.reorder_accounts(&ids));
    }
}

fn grip_dots(p: Palette) -> Div {
    let dot = || div().size(u(3.0)).rounded_full().bg(p.text2);
    div().flex().flex_row().gap(u(3.0)).children((0..2).map(|_| div().flex().flex_col().gap(u(3.0)).child(dot()).child(dot()).child(dot())))
}

impl Render for AccountsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let accounts = self.accounts(cx);
        let count = accounts.len();
        while self.grips.len() < count {
            self.grips.push(cx.focus_handle());
        }
        let rows = accounts.into_iter().enumerate().map(|(i, a)| {
            let id = a.id;
            let email = a.email.clone();
            let grip_focus = self.grips[i].clone();
            let ghost_email = email.clone();
            let confirming = self.confirm_remove == Some(id);
            let swatches = ACCOUNT_SWATCHES.iter().enumerate().map(|(si, &rgb_v)| {
                let hex = swatch_hex(rgb_v);
                let selected = a.color.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(&hex));
                div()
                    .id(SharedString::from(format!("swatch-{id}-{si}")))
                    .size(u(30.0))
                    .flex_none()
                    .rounded_full()
                    .p(u(2.0))
                    .border_2()
                    .border_color(if selected { p.text1 } else { gpui_kit::transparent_black() })
                    .cursor_pointer()
                    .tooltip(tooltip(t_args("accounts.setColor", &[("color", &hex)])))
                    .child(div().size_full().rounded_full().bg(rgb(rgb_v)))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_color(id, if selected { None } else { Some(hex.clone()) }, cx)))
            });
            let grip = div()
                .id(SharedString::from(format!("grip-{id}")))
                .track_focus(&grip_focus)
                .flex_none()
                .p(u(9.0))
                .rounded_full()
                .cursor_grab()
                .hover(move |s| s.bg(p.hover))
                .focus(move |s| s.bg(p.hover))
                .tooltip(tooltip(t("accounts.reorder")))
                .child(grip_dots(p))
                .on_drag(DragAccount { index: i, email: ghost_email }, move |d, _, _, cx| {
                    let email = d.email.clone();
                    cx.new(|_| DragGhost { email, p })
                })
                .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                    let target = match ev.keystroke.key.as_str() {
                        "up" if i > 0 => i - 1,
                        "down" if i + 1 < count => i + 1,
                        _ => return,
                    };
                    cx.stop_propagation();
                    this.commit(i, target, cx);
                    if let Some(h) = this.grips.get(target) {
                        window.focus(h, cx);
                    }
                }));
            let remove_btn = div()
                .id(SharedString::from(format!("remove-{id}")))
                .flex_none()
                .p(u(6.0))
                .rounded_full()
                .cursor_pointer()
                .hover(move |s| s.bg(p.hover))
                .tooltip(tooltip(t("accounts.remove")))
                .child(icon(ic::TRASH, 18.0).text_color(p.text2))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.confirm_remove = Some(id);
                    cx.notify();
                }));
            div()
                .id(SharedString::from(format!("account-row-{id}")))
                .flex()
                .flex_col()
                .border_t_1()
                .border_color(p.hairline_strong)
                .drag_over::<DragAccount>(move |s, d, _, _| if d.index < i { s.border_t_2().border_color(p.text1) } else { s.border_b_2().border_color(p.text1) })
                .on_drop(cx.listener(move |this, d: &DragAccount, _, cx| this.commit(d.index, i, cx)))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(u(16.0))
                        .py(u(16.0))
                        .child(grip)
                        .child(account_avatar(&a.email, a.color.as_deref(), 32.0, p))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().text_size(u(14.0)).text_color(p.text1).child(name_from_email(&a.email).to_string()))
                                .child(div().truncate().text_size(u(13.0)).text_color(p.text2).child(a.email.clone())),
                        )
                        .child(div().flex().flex_row().gap(u(2.0)).flex_none().children(swatches))
                        .child(remove_btn),
                )
                .when(confirming, |d| {
                    d.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(u(12.0))
                            .pb(u(14.0))
                            .child(div().flex_1().text_size(u(13.0)).text_color(p.text2).child(t_args("accounts.removeConfirm", &[("email", &email)])))
                            .child(outline_pill(SharedString::from(format!("remove-cancel-{id}")), t("common.cancel"), false, p).on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_remove = None;
                                cx.notify();
                            })))
                            .child(
                                outline_pill(SharedString::from(format!("remove-ok-{id}")), t("accounts.remove"), false, p)
                                    .text_color(p.danger)
                                    .on_click(cx.listener(move |this, _, _, cx| this.remove(id, cx))),
                            ),
                    )
                })
        });
        div().flex().flex_col().children(rows)
    }
}
