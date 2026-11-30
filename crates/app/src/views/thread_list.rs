//! The middle column: list toolbar (select all, refresh, bulk actions, pagination), the grouped thread
//! rows (virtualised `list`, date groups, unread styling, star, multi-select, density) and the bespoke
//! drafts/snoozed panels. Ports `ListToolbar.tsx` and `ThreadList.tsx`.

use gn_core::label_color::map_label_color_to_design_pair;
use gn_core::loading_state::{LoadState, Placeholder, load_placeholder};
use gn_core::selection::SelectionMode;
use gn_core::settings::density_padding;
use gn_core::view::View;
use gn_core::{BulkAction, LabelType, ThreadRow};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::widgets::{CheckState, checkbox, icon, icon_button, loading_block, spinner, tooltip};
use crate::app::{MailApp, MailAppEvent};
use crate::i18n::{t, t_args};
use crate::icon_data as ic;
use crate::logic::{ListRow, group_key, hex_u32, long_date, page_label, short_date};
use crate::theme::{Palette, u};

const STAR_ON: u32 = 0xf9ab00;
const STAR_OFF: u32 = 0xc5c9ce;
const IMPORTANT_COLOR: u32 = 0xf2b30a;

impl MailApp {
    pub(crate) fn render_list_column(&mut self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let visible_selected = self.threads.iter().filter(|t| self.sel.selected.contains(&t.id)).count();
        let all_selected = !self.threads.is_empty() && visible_selected == self.threads.len();
        let some_selected = visible_selected > 0 && !all_selected;
        let refreshing = self.busy.refresh > 0 || self.busy.remote > 0;
        let paginated = matches!(self.view, View::Inbox | View::Label { .. });

        let round = |id: &'static str, glyph: &'static str, color: Hsla| icon_button(id, glyph, 40.0, 20.0, color, p);
        let toolbar = div()
            .h(u(48.0))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(u(2.0))
            .px(u(12.0))
            .border_b_1()
            .border_color(p.hairline)
            .child(
                div()
                    .id("select-all")
                    .size(u(40.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.hover))
                    .tooltip(tooltip(t("toolbar.select")))
                    .child(checkbox(
                        if all_selected {
                            CheckState::Checked
                        } else if some_selected {
                            CheckState::Partial
                        } else {
                            CheckState::Unchecked
                        },
                        p,
                    ))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_select_all(cx))),
            )
            .child(
                div()
                    .id("refresh")
                    .size(u(40.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .text_color(p.text2)
                    .hover(move |s| s.bg(p.hover))
                    .tooltip(tooltip(t(if refreshing { "loading.refreshing" } else { "toolbar.refresh" })))
                    .child(if refreshing { spinner("refresh-spin", 20.0, p.text2).into_any_element() } else { icon(ic::REFRESH, 20.0).text_color(p.text2).into_any_element() })
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            )
            .when(visible_selected > 0, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(u(2.0))
                        .pl(u(6.0))
                        .child(round("bulk-archive", ic::ARCHIVE, p.text2).tooltip(tooltip(t("toolbar.archive"))).on_click(cx.listener(|this, _, _, cx| this.bulk_action(BulkAction::Archive, cx))))
                        .child(round("bulk-trash", ic::TRASH, p.text2).tooltip(tooltip(t("toolbar.delete"))).on_click(cx.listener(|this, _, _, cx| this.bulk_action(BulkAction::Trash, cx))))
                        .child(round("bulk-read", ic::MARK_READ, p.text2).tooltip(tooltip(t("toolbar.markRead"))).on_click(cx.listener(|this, _, _, cx| this.bulk_action(BulkAction::MarkRead, cx)))),
                )
            })
            .child(div().flex_1())
            .when(paginated, |d| {
                let (has_prev, has_next) = (self.has_prev_page(), self.has_next_page());
                let page = self.page;
                let nav = |id: &'static str, glyph: &'static str, enabled: bool| {
                    let b = icon_button(id, glyph, 40.0, 20.0, if enabled { p.text2 } else { p.hairline_strong }, p);
                    if enabled { b } else { b.cursor_default() }
                };
                d.child(div().text_size(u(13.0)).text_color(p.text2).child(page_label(self.page, self.total, self.settings.page_size.value())))
                    .child(
                        nav("page-prev", ic::CHEVRON_LEFT, has_prev)
                            .tooltip(tooltip(t("toolbar.newer")))
                            .on_click(cx.listener(move |this, _, _, cx| if has_prev { this.goto_page(page - 1, cx) })),
                    )
                    .child(
                        nav("page-next", ic::CHEVRON_RIGHT, has_next)
                            .tooltip(tooltip(t("toolbar.older")))
                            .on_click(cx.listener(move |this, _, _, cx| if has_next { this.goto_page(page + 1, cx) })),
                    )
            });

        let syncing = !self.backfill_done;
        let note = div().when(self.list_note.is_some() || syncing, |d| {
            d.flex()
                .flex_row()
                .items_center()
                .gap(u(8.0))
                .px(u(12.0))
                .py(u(8.0))
                .text_size(u(12.0))
                .text_color(p.text2)
                .when(refreshing || syncing, |d| d.child(spinner("note-spin", 12.0, p.text2)))
                .when_some(self.list_note.clone(), |d, n| d.child(n))
                .when(syncing, |d| d.child(t("threadList.syncing")))
        });

        let placeholder = load_placeholder(LoadState {
            has_content: !self.threads.is_empty(),
            loading: self.busy.list > 0,
            spinner_ready: self.list_spinner_ready,
        });
        let body: AnyElement = match placeholder {
            Placeholder::Content => list(self.list_state.clone(), cx.processor(|this, ix: usize, window, cx| this.render_list_row(ix, window, cx)))
                .size_full()
                .into_any_element(),
            Placeholder::Spinner => loading_block("list-spin", t("loading.threads"), p).into_any_element(),
            Placeholder::Empty => div().text_center().text_size(u(14.0)).text_color(p.text2).py(u(80.0)).px(u(20.0)).child(t("threadList.empty")).into_any_element(),
            Placeholder::Blank => div().into_any_element(),
        };

        div()
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .when(self.settings.pane_layout == gn_core::settings::PaneLayout::Right, |d| d.border_r_1().border_color(p.hairline))
            .child(toolbar)
            .child(note)
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }

    fn render_list_row(&mut self, ix: usize, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = crate::theme::pal(cx);
        match self.rows.get(ix).copied() {
            Some(ListRow::Header(label)) => div()
                .w_full()
                .px(u(16.0))
                .pt(u(14.0))
                .pb(u(6.0))
                .text_size(u(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text2)
                .child(t(group_key(label)))
                .into_any_element(),
            Some(ListRow::Thread(i)) => match self.threads.get(i).cloned() {
                Some(thread) => self.render_thread_row(&thread, p, cx),
                None => div().into_any_element(),
            },
            None => div().into_any_element(),
        }
    }

    fn render_thread_row(&mut self, thread: &ThreadRow, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let (pad_v, pad_h) = density_padding(self.settings.density);
        let id = thread.id.clone();
        let open = self.open_thread_id.as_deref() == Some(thread.id.as_str());
        let checked = self.sel.selected.contains(&thread.id);
        let starred = thread.label_ids.iter().any(|l| l == "STARRED");
        let important = thread.label_ids.iter().any(|l| l == "IMPORTANT");
        let removing = self.removing.contains(&thread.id);
        // Selected overrides read/unread/open (design row background).
        let row_bg = if checked {
            p.row_selected
        } else if open {
            p.row_open
        } else if thread.unread {
            p.surface
        } else {
            p.surface_raised
        };
        let hover_bg = row_bg.blend(p.hover);
        let chip = thread
            .label_ids
            .iter()
            .find_map(|lid| self.labels.iter().find(|l| &l.id == lid && l.kind == LabelType::User))
            .map(|l| {
                let pair = map_label_color_to_design_pair(l.color.as_deref());
                let short = l.name.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or(&l.name).to_string();
                (hex_u32(pair.fg).unwrap_or(0x5f6368), hex_u32(pair.bg).unwrap_or(0xf1f3f4), short)
            });
        let weight = if thread.unread { FontWeight::BOLD } else { FontWeight::NORMAL };
        let date_color = if thread.unread { p.text1 } else { p.text2 };
        let account = self.active;

        let (open_id, select_id, ctx_thread, star_thread, snooze_thread) = (id.clone(), id.clone(), thread.clone(), thread.clone(), thread.clone());
        let (archive_id, trash_id, read_id) = (id.clone(), id.clone(), id.clone());
        let check_id = id.clone();
        let _ = select_id;

        let action_btn = |key: &'static str, glyph: &'static str, tip: String| {
            icon_button(SharedString::from(format!("{key}-{id}")), glyph, 26.0, 18.0, p.text2, p).tooltip(tooltip(tip))
        };

        div()
            .id(SharedString::from(format!("thread-{id}")))
            .w_full()
            .group("thread-row")
            .relative()
            .flex()
            .flex_row()
            .items_start()
            .gap(u(8.0))
            .py(u(pad_v))
            .px(u(pad_h))
            .border_b_1()
            .border_color(p.hairline)
            .bg(row_bg)
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .when(removing, |d| d.opacity(0.35))
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                let m = ev.modifiers();
                if m.shift {
                    this.select_thread(&open_id, SelectionMode::Range, cx);
                } else if m.control || m.platform {
                    this.select_thread(&open_id, SelectionMode::Toggle, cx);
                } else if let Some(account) = this.active {
                    this.open_thread(account, open_id.clone(), cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |_, ev: &MouseDownEvent, _, cx| {
                    if let Some(account_id) = account {
                        cx.emit(MailAppEvent::ThreadContextMenu { account_id, thread: ctx_thread.clone(), position: ev.position });
                    }
                }),
            )
            .when(self.accounts.len() > 1, |d| {
                d.on_drag(
                    crate::interactions::drag::ThreadDrag { account_id: account.unwrap_or(-1), thread_id: id.clone(), subject: thread.subject.clone() },
                    crate::interactions::drag::ThreadDrag::start,
                )
            })
            .child(
                div()
                    .id(SharedString::from(format!("check-{id}")))
                    .mt(px(2.0))
                    .flex_none()
                    .child(checkbox(if checked { CheckState::Checked } else { CheckState::Unchecked }, p))
                    .tooltip(tooltip(t(if checked { "threadList.deselect" } else { "threadList.select" })))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        let mode = if ev.modifiers().shift { SelectionMode::Range } else { SelectionMode::Toggle };
                        this.select_thread(&check_id, mode, cx);
                    })),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(u(2.0))
                    .child(
                        div()
                            .relative()
                            .min_w_0()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(u(8.0))
                            .child(div().min_w_0().truncate().text_size(u(14.0)).text_color(p.text1).font_weight(weight).child(thread.participants.clone()))
                            .when_some(chip, |d, (fg, bg, name)| {
                                d.child(div().flex_none().rounded(u(4.0)).px(u(8.0)).py(px(1.0)).text_size(u(11.0)).font_weight(FontWeight::MEDIUM).text_color(rgb(fg)).bg(rgb(bg)).child(name))
                            })
                            .child(
                                div()
                                    .ml_auto()
                                    .flex_none()
                                    .text_size(u(12.0))
                                    .text_color(date_color)
                                    .font_weight(weight)
                                    .group_hover("thread-row", |s| s.opacity(0.0))
                                    .child(short_date(thread.last_message_at)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .right(u(-4.0))
                                    .invisible()
                                    .group_hover("thread-row", |s| s.visible())
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(u(4.0))
                                    .pl(u(8.0))
                                    .bg(row_bg)
                                    .child(action_btn("archive", ic::ARCHIVE, t("toolbar.archive")).on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.archive_thread(&archive_id, cx);
                                    })))
                                    .child(action_btn("trash", ic::TRASH, t("toolbar.delete")).on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.trash_thread(&trash_id, cx);
                                    })))
                                    .child(
                                        action_btn(
                                            "read",
                                            if thread.unread { ic::MARK_READ } else { ic::MARK_UNREAD },
                                            t(if thread.unread { "threadList.markRead" } else { "threadList.markUnread" }),
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.toggle_read(&read_id, cx);
                                        })),
                                    )
                                    .child(action_btn("snooze", ic::SNOOZE, t("threadList.snooze")).on_click(cx.listener(move |_, ev: &ClickEvent, _, cx| {
                                        cx.stop_propagation();
                                        if let Some(account_id) = account {
                                            cx.emit(MailAppEvent::SnoozeRequested { account_id, thread: snooze_thread.clone(), position: ev.position() });
                                        }
                                    }))),
                            ),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(u(6.0))
                            .overflow_hidden()
                            .text_size(u(13.0))
                            .text_color(if thread.unread { p.text1 } else { p.text2 })
                            .font_weight(if thread.unread { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                            .when(important, |d| {
                                d.child(div().id("important-marker").flex_none().text_color(rgb(IMPORTANT_COLOR)).tooltip(tooltip(t("threadList.important"))).child(icon(ic::IMPORTANT, 14.0).text_color(rgb(IMPORTANT_COLOR))))
                            })
                            .child(div().min_w_0().truncate().child(thread.subject.clone())),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(u(8.0))
                            .child(div().min_w_0().flex_1().truncate().text_size(u(13.0)).text_color(p.text3).child(gn_core::html::decode_entities(&thread.snippet)))
                            .child(
                                div()
                                    .id(SharedString::from(format!("star-{id}")))
                                    .flex_none()
                                    .text_color(rgb(if starred { STAR_ON } else { STAR_OFF }))
                                    .child(icon(if starred { ic::STAR_FILLED } else { ic::STAR }, 18.0).text_color(rgb(if starred { STAR_ON } else { STAR_OFF })))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.toggle_star(&star_thread, cx);
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// The drafts panel (left of the reader while the Drafts view is open).
    pub(crate) fn render_drafts_panel(&mut self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let placeholder = load_placeholder(LoadState {
            has_content: !self.drafts.is_empty(),
            loading: self.busy.list > 0,
            spinner_ready: self.list_spinner_ready,
        });
        let rows: Vec<AnyElement> = self
            .drafts
            .iter()
            .map(|d| {
                let draft = d.clone();
                let del = d.clone();
                let subject = if d.payload.subject.is_empty() { t("common.noSubject") } else { d.payload.subject.clone() };
                div()
                    .id(SharedString::from(format!("draft-{}", d.draft_id)))
                    .group("draft-row")
                    .relative()
                    .py(u(10.0))
                    .pl(u(12.0))
                    .pr(u(40.0))
                    .border_b_1()
                    .border_color(p.hairline)
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.surface_raised))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_draft(&draft, cx)))
                    .child(div().truncate().font_weight(FontWeight::BOLD).child(subject.clone()))
                    .child(div().truncate().text_size(u(12.0)).text_color(p.text2).child(d.payload.to.join(", ")))
                    .child(div().text_size(u(11.0)).text_color(p.text3).child(long_date(d.updated_at)))
                    .child(
                        icon_button(SharedString::from(format!("draft-del-{}", d.draft_id)), ic::TRASH, 32.0, 16.0, p.text2, p)
                            .absolute()
                            .top(u(8.0))
                            .right(u(8.0))
                            .invisible()
                            .group_hover("draft-row", |s| s.visible())
                            .tooltip(tooltip(t("drafts.delete")))
                            .on_click(cx.listener(move |_, _, window, cx| {
                                cx.stop_propagation();
                                let named = if del.payload.subject.is_empty() { t("common.noSubject") } else { del.payload.subject.clone() };
                                let msg = t_args("drafts.deleteConfirm", &[("subject", &named)]);
                                let (yes, no) = (t("drafts.delete"), t("common.cancel"));
                                let answer = window.prompt(PromptLevel::Warning, &msg, None, &[yes.as_str(), no.as_str()], cx);
                                let id = del.draft_id.clone();
                                cx.spawn(async move |this, cx| {
                                    if answer.await == Ok(0) {
                                        this.update(cx, |this, cx| this.discard_draft(&id, cx)).ok();
                                    }
                                })
                                .detach();
                            })),
                    )
                    .into_any_element()
            })
            .collect();
        div()
            .id("drafts-panel")
            .w(u(320.0))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(p.hairline)
            .when(placeholder == Placeholder::Spinner, |d| d.child(loading_block("drafts-spin", t("loading.drafts"), p)))
            .when(placeholder == Placeholder::Empty, |d| d.child(div().p(u(12.0)).text_size(u(14.0)).text_color(p.text2).child(t("drafts.empty"))))
            .children(rows)
            .into_any_element()
    }

    /// The snoozed panel (left of the reader while the Snoozed view is open).
    pub(crate) fn render_snoozed_panel(&mut self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let loading = self.busy.list > 0;
        let placeholder = load_placeholder(LoadState { has_content: !self.snoozed.is_empty(), loading, spinner_ready: self.list_spinner_ready });
        let rows: Vec<AnyElement> = self
            .snoozed
            .iter()
            .map(|s| {
                let open_id = s.thread.id.clone();
                let un_id = s.thread.id.clone();
                div()
                    .id(SharedString::from(format!("snoozed-{}", s.thread.id)))
                    .px(u(8.0))
                    .py(u(8.0))
                    .border_b_1()
                    .border_color(p.hairline)
                    .cursor_pointer()
                    .hover(move |d| d.bg(p.surface_raised))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(account) = this.active {
                            this.open_thread(account, open_id.clone(), cx);
                        }
                    }))
                    .child(div().truncate().child(s.thread.subject.clone()))
                    .child(div().truncate().text_size(u(13.0)).text_color(p.text2).child(gn_core::html::decode_entities(&s.thread.snippet)))
                    .child(div().mt(px(2.0)).text_size(u(12.0)).text_color(p.text2).child(t_args("snoozed.until", &[("date", &long_date(s.wake_at))])))
                    .child(
                        div().mt(u(4.0)).child(
                            div()
                                .id(SharedString::from(format!("unsnooze-{}", s.thread.id)))
                                .w_auto()
                                .self_start()
                                .px(u(8.0))
                                .py(u(4.0))
                                .rounded_full()
                                .text_size(u(14.0))
                                .hover(move |d| d.bg(p.hover))
                                .child(t("snoozed.unsnooze"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.unsnooze_thread(&un_id, cx);
                                })),
                        ),
                    )
                    .into_any_element()
            })
            .collect();
        div()
            .id("snoozed-panel")
            .w(u(384.0))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(p.hairline)
            .child(
                div().p(u(8.0)).child(
                    div()
                        .id("snoozed-refresh")
                        .w_auto()
                        .self_start()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(u(6.0))
                        .px(u(8.0))
                        .py(u(4.0))
                        .rounded_full()
                        .text_size(u(14.0))
                        .cursor_pointer()
                        .hover(move |d| d.bg(p.hover))
                        .child(if loading { spinner("snoozed-spin", 16.0, p.text2).into_any_element() } else { icon(ic::REFRESH, 16.0).text_color(p.text2).into_any_element() })
                        .child(t("snoozed.refresh"))
                        .on_click(cx.listener(|this, _, _, cx| this.reload_snoozed(cx))),
                ),
            )
            .when(placeholder == Placeholder::Spinner, |d| d.child(loading_block("snoozed-load", t("loading.snoozed"), p)))
            .when(placeholder == Placeholder::Empty, |d| d.child(div().px(u(8.0)).py(u(8.0)).text_size(u(14.0)).text_color(p.text2).child(t("snoozed.empty"))))
            .children(rows)
            .into_any_element()
    }
}
