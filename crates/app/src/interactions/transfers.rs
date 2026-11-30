//! Cross-account copy UI: the confirm-then-transfer flows for a dropped thread or label, the floating
//! drop bar (`DropBar.tsx`) shown while one is dragged, and the transfer status strip (waiting /
//! failed copies with Retry and Discard) that sits above the toast.

use gn_core::drop_targets::drop_targets;
use gn_core::{ConnectionState, TransferState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::drag::{ActiveDragKind, LabelDrag, ThreadDrag};
use super::Host;
use crate::i18n::{t, t_args};
use crate::icon_data as ic;
use crate::logic::{hex_u32, initial_of};
use crate::theme::{Palette, u};
use crate::views::widgets::icon;

impl Host {
    fn account_email(&self, id: i64, cx: &App) -> Option<String> {
        self.app.read(cx).accounts().iter().find(|a| a.id == id).map(|a| a.email.clone())
    }

    /// Copies a dragged thread to `target` after a confirmation; the strip then reports progress.
    pub(super) fn copy_thread(&mut self, target: i64, payload: ThreadDrag, window: &mut Window, cx: &mut Context<Self>) {
        if payload.account_id == target {
            return;
        }
        let Some(email) = self.account_email(target, cx) else { return };
        let message = t_args("transfer.confirm", &[("email", &email)]);
        self.confirm(
            message,
            false,
            move |this, _, cx| {
                let (source, thread_id, email) = (payload.account_id, payload.thread_id.clone(), email.clone());
                this.app.update(cx, move |app, cx| {
                    app.run_bg(
                        cx,
                        move |b| b.transfer_thread(source, &thread_id, target),
                        |app, r, cx| {
                            if let Err(e) = r {
                                app.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx);
                            }
                        },
                    );
                    app.toast(t_args("transfer.copying", &[("email", &email)]), cx);
                });
            },
            window,
            cx,
        );
    }

    /// Copies a label's mail to `target`: previews how much would be imported/labelled, asks, starts.
    pub(super) fn copy_label(&mut self, target: i64, payload: LabelDrag, window: &mut Window, cx: &mut Context<Self>) {
        if payload.account_id == target {
            return;
        }
        let email = self.account_email(target, cx).unwrap_or_default();
        let backend = self.app.read(cx).backend().clone();
        let (source, label_id) = (payload.account_id, payload.label_id.clone());
        cx.spawn_in(window, async move |this, cx| {
            let preview = cx.background_spawn(async move { backend.preview_label_copy(source, &label_id, target) }).await;
            this.update_in(cx, |this, window, cx| {
                let preview = match preview {
                    Ok(p) => p,
                    Err(e) => {
                        this.app.update(cx, |app, cx| app.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx));
                        return;
                    }
                };
                let (import, apply) = (preview.to_import, preview.to_apply);
                if import + apply == 0 {
                    this.app.update(cx, |app, cx| app.toast(t("labelCopy.nothing"), cx));
                    return;
                }
                let (count, apply_count) = (import.to_string(), apply.to_string());
                let message = if import > 0 && apply > 0 {
                    t_args("labelCopy.confirmBoth", &[("count", &count), ("applyCount", &apply_count), ("email", &email)])
                } else if import > 0 {
                    t_args("labelCopy.confirmImport", &[("count", &count), ("email", &email)])
                } else {
                    t_args("labelCopy.confirmLabel", &[("count", &apply_count), ("email", &email)])
                };
                let email = email.clone();
                this.confirm(
                    message,
                    false,
                    move |this, _, cx| {
                        let (p, email) = (payload.clone(), email.clone());
                        this.app.update(cx, move |app, cx| {
                            app.run_bg(
                                cx,
                                move |b| b.start_label_copy(p.account_id, &p.label_id, &p.label_name, target),
                                |app, r, cx| {
                                    if let Err(e) = r {
                                        app.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx);
                                    }
                                },
                            );
                            app.toast(t_args("transfer.copying", &[("email", &email)]), cx);
                        });
                    },
                    window,
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    /// The floating "Copy to:" bar, one drop card per other account, while a thread/label is dragged.
    pub(super) fn render_drop_bar(&mut self, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !cx.has_active_drag() {
            if cx.has_global::<ActiveDragKind>() {
                cx.remove_global::<ActiveDragKind>();
            }
            return None;
        }
        cx.try_global::<ActiveDragKind>()?;
        let app = self.app.read(cx);
        let active = app.active_account();
        let targets: Vec<(i64, String, Option<String>)> =
            drop_targets(app.accounts(), active).into_iter().map(|a| (a.id, a.email.clone(), a.color.clone())).collect();
        if targets.is_empty() {
            return None;
        }
        // Re-render every frame so the bar disappears as soon as the drag ends.
        window.request_animation_frame();
        let cards = targets.into_iter().map(|(id, email, color)| {
            let swatch: Hsla = color.as_deref().and_then(hex_u32).map_or(p.accent, |c| rgb(c).into());
            let hot = move |s: StyleRefinement| s.border_color(p.accent).bg(p.accent_soft);
            div()
                .id(SharedString::from(format!("drop-{id}")))
                .flex()
                .flex_row()
                .items_center()
                .gap(u(10.0))
                .px(u(12.0))
                .py(u(12.0))
                .rounded(u(8.0))
                .border_1()
                .border_color(p.hairline)
                .cursor_copy()
                .drag_over::<ThreadDrag>(move |s, _, _, _| hot(s))
                .drag_over::<LabelDrag>(move |s, _, _, _| hot(s))
                .on_drop(cx.listener(move |this, d: &ThreadDrag, window, cx| this.copy_thread(id, d.clone(), window, cx)))
                .on_drop(cx.listener(move |this, d: &LabelDrag, window, cx| this.copy_label(id, d.clone(), window, cx)))
                .child(
                    div()
                        .size(u(36.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(swatch)
                        .text_size(u(14.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(0xffffff))
                        .child(initial_of(&email)),
                )
                .child(div().text_size(u(13.0)).text_color(p.text1).child(email))
        });
        Some(
            div()
                .absolute()
                .top(u(12.0))
                .left_0()
                .w_full()
                .flex()
                .flex_row()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(u(8.0))
                        .px(u(12.0))
                        .py(u(10.0))
                        .rounded(u(12.0))
                        .border_1()
                        .border_color(p.hairline_strong)
                        .bg(p.surface)
                        .shadow_lg()
                        .occlude()
                        .child(div().mr(u(4.0)).text_size(u(13.0)).text_color(p.text2).child(t("dropBar.copyTo")))
                        .children(cards),
                )
                .into_any_element(),
        )
    }

    /// Pending / failed cross-account copies, stacked bottom-left above the toast.
    pub(super) fn render_transfer_strip(&mut self, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.transfers.is_empty() {
            return None;
        }
        let app = self.app.read(cx);
        let toast_up = app.toast.is_some();
        let state_of = |id: i64| app.accounts().iter().find(|a| a.id == id);
        let rows: Vec<AnyElement> = self
            .transfers
            .iter()
            .map(|tr| {
                // A pending transfer is held (not retrying) while its source or target needs reconnect.
                let reconnect_needed = |id: i64| state_of(id).is_some_and(|a| a.connection_state == ConnectionState::ReconnectNeeded);
                let held = tr.state != TransferState::Failed && (reconnect_needed(tr.source_account_id) || reconnect_needed(tr.target_account_id));
                let failed = tr.state == TransferState::Failed;
                let email = state_of(tr.target_account_id).map(|a| a.email.clone()).unwrap_or_default();
                let mut text = String::new();
                if held {
                    text.push_str(&t("transfer.waitingReconnect"));
                }
                text.push_str(&t_args("transfer.copyLine", &[("subject", &tr.thread_subject), ("email", &email)]));
                if let Some(e) = &tr.last_error {
                    text.push_str(&format!(" ({e})"));
                }
                let id = tr.id;
                let link = |key: &'static str, label: String| {
                    div()
                        .id(SharedString::from(format!("tr-{key}-{id}")))
                        .flex_none()
                        .cursor_pointer()
                        .text_color(rgb(0xa8c7fa))
                        .hover(|s| s.text_decoration_1())
                        .child(label)
                };
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(8.0))
                    .px(u(20.0))
                    .py(u(14.0))
                    .rounded(u(8.0))
                    .bg(p.toast_bg)
                    .text_size(u(14.0))
                    .text_color(rgb(0xe8eaed))
                    .shadow_lg()
                    .occlude()
                    .child(icon(if failed { ic::WARNING } else { ic::CLOCK }, 14.0).text_color(rgb(0xe8eaed)))
                    .child(div().min_w_0().child(text))
                    .when(failed, |d| {
                        d.child(link("retry", t("outbox.retry")).on_click(cx.listener(move |this, _, _, cx| this.transfer_call(id, true, cx))))
                            .child(link("discard", t("outbox.discard")).on_click(cx.listener(move |this, _, _, cx| this.transfer_call(id, false, cx))))
                    })
                    .into_any_element()
            })
            .collect();
        Some(
            div()
                .absolute()
                .left(u(24.0))
                .bottom(u(if toast_up { 86.0 } else { 24.0 }))
                .max_w(u(520.0))
                .flex()
                .flex_col()
                .gap(u(8.0))
                .children(rows)
                .into_any_element(),
        )
    }

    fn transfer_call(&mut self, id: i64, retry: bool, cx: &mut Context<Self>) {
        self.app.update(cx, move |app, cx| {
            app.run_bg(
                cx,
                move |b| if retry { b.retry_transfer(id) } else { b.discard_transfer(id) },
                |app, r, cx| {
                    if let Err(e) = r {
                        app.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx);
                    }
                },
            );
        });
    }
}

