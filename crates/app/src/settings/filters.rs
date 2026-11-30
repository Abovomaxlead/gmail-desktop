//! The Filters & Blocked tab: lists, creates and deletes one account's Gmail filters and its blocked
//! senders (a block is a filter that sends mail from one address to Trash, see `gn_core::filters`).
//! Server-first; a missing settings scope shows the reconnect banner. Deleting a filter and unblocking
//! an address are confirmed inline on the row (the Electron app used `window.confirm`).

use gn_core::filters::{block_filter_for, filter_describe, filter_spec_validate, is_block_filter, sys};
use gn_core::scope::SettingsOutcome;
use gn_core::{BackendEvent, FilterActions, FilterCriteria, FilterRow, FilterSpec, LabelRow, LabelType, StoreScope};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::banners::*;
use super::primitives::*;
use super::server::{run_bg_in, settings_account};
use crate::app::{MailApp, MailAppEvent};
use crate::i18n::{t, t_args, translate};
use crate::icon_data as ic;
use crate::theme::{Palette, pal, u};
use crate::views::widgets::{icon, spinner, tooltip};

#[derive(Clone, PartialEq, Eq)]
enum Confirm {
    Delete(String),
    Unblock(String),
}

/// The create-filter form's state.
#[derive(Default)]
struct Form {
    open: bool,
    has_attachment: bool,
    skip_inbox: bool,
    mark_read: bool,
    star: bool,
    delete: bool,
    never_spam: bool,
    apply_label: Option<String>,
    error: Option<String>,
    busy: bool,
}

pub struct FiltersPanel {
    app: Entity<MailApp>,
    account: Option<(i64, String)>,
    generation: u64,
    /// `None` while loading.
    filters: Option<Vec<FilterRow>>,
    scope_error: bool,
    load_error: Option<String>,
    confirm: Option<Confirm>,
    form: Form,
    from: Entity<InputState>,
    to: Entity<InputState>,
    subject: Entity<InputState>,
    query: Entity<InputState>,
    negated: Entity<InputState>,
    block_addr: Entity<InputState>,
    block_busy: bool,
    select: SelectState,
    _subs: Vec<Subscription>,
}

impl FiltersPanel {
    pub fn new(app: Entity<MailApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = |label: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            let _ = label;
            cx.new(|cx| InputState::new(window, cx))
        };
        let from = input("from", window, cx);
        let to = input("to", window, cx);
        let subject = input("subject", window, cx);
        let query = input("query", window, cx);
        let negated = input("negated", window, cx);
        let block_addr = cx.new(|cx| InputState::new(window, cx).placeholder("name@example.com"));

        let mut subs = Vec::new();
        subs.push(cx.observe_in(&app, window, |this, _, window, cx| this.sync(window, cx)));
        subs.push(cx.subscribe_in(&app, window, |this, _, ev: &MailAppEvent, window, cx| {
            if let MailAppEvent::Backend(BackendEvent::StoreChanged(e)) = ev
                && e.scope == StoreScope::Accounts
                && this.scope_error
            {
                this.reload(window, cx);
            }
        }));
        subs.push(cx.subscribe_in(&block_addr, window, |this, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.block(window, cx);
            }
        }));
        subs.push(cx.observe(&block_addr, |_, _, cx| cx.notify()));

        let mut this = Self {
            app,
            account: None,
            generation: 0,
            filters: None,
            scope_error: false,
            load_error: None,
            confirm: None,
            form: Form::default(),
            from,
            to,
            subject,
            query,
            negated,
            block_addr,
            block_busy: false,
            select: SelectState::default(),
            _subs: subs,
        };
        this.sync(window, cx);
        this
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let account = settings_account(&self.app, cx).map(|a| (a.id, a.email));
        if account.as_ref().map(|a| a.0) != self.account.as_ref().map(|a| a.0) {
            self.account = account;
            self.confirm = None;
            self.reload(window, cx);
        } else if let (Some(cur), Some(new)) = (self.account.as_mut(), account) {
            cur.1 = new.1;
        }
        cx.notify();
    }

    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.filters = None;
        self.scope_error = false;
        self.load_error = None;
        let Some((id, _)) = self.account else {
            cx.notify();
            return;
        };
        let backend = self.app.read(cx).backend().clone();
        run_bg_in(
            window,
            cx,
            backend,
            move |b| b.list_filters(id),
            move |this, res, _, cx| {
                if this.generation != generation {
                    return;
                }
                match res {
                    Ok(SettingsOutcome::Value(f)) => this.filters = Some(f),
                    Ok(SettingsOutcome::ScopeError) => {
                        this.scope_error = true;
                        this.filters = Some(Vec::new());
                    }
                    Ok(SettingsOutcome::Unavailable) => this.filters = Some(Vec::new()),
                    Err(e) => {
                        this.load_error = Some(format!("{e:#}"));
                        this.filters = Some(Vec::new());
                    }
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    fn reconnect(&mut self, cx: &mut Context<Self>) {
        if let Some((id, _)) = self.account {
            self.app.update(cx, |a, cx| a.reconnect_account(id, cx));
        }
    }

    fn remove(&mut self, filter_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm = None;
        let Some((id, _)) = self.account else { return };
        let backend = self.app.read(cx).backend().clone();
        run_bg_in(
            window,
            cx,
            backend,
            move |b| b.delete_filter(id, &filter_id),
            |this, res, window, cx| {
                if matches!(res, Ok(SettingsOutcome::ScopeError)) {
                    this.scope_error = true;
                }
                this.reload(window, cx);
            },
        );
        cx.notify();
    }

    /// Creates a filter; `done` gets the inline error (`None` on success, after the list reloaded).
    fn create(&mut self, spec: FilterSpec, window: &mut Window, cx: &mut Context<Self>, done: impl FnOnce(&mut Self, Option<String>, &mut Window, &mut Context<Self>) + 'static) {
        let Some((id, _)) = self.account else { return };
        let backend = self.app.read(cx).backend().clone();
        run_bg_in(
            window,
            cx,
            backend,
            move |b| b.create_filter(id, spec),
            move |this, res, window, cx| match res {
                Ok(SettingsOutcome::ScopeError) => {
                    this.scope_error = true;
                    done(this, Some(t("filters.reconnectToManage")), window, cx);
                    cx.notify();
                }
                Ok(_) => {
                    this.reload(window, cx);
                    done(this, None, window, cx);
                }
                // A non-scope server error: surfaced inline instead of leaving the form silently stuck.
                Err(e) => {
                    done(this, Some(format!("{e:#}")), window, cx);
                    cx.notify();
                }
            },
        );
    }

    fn input_text(input: &Entity<InputState>, cx: &App) -> Option<String> {
        let v = input.read(cx).value().trim().to_string();
        (!v.is_empty()).then_some(v)
    }

    fn build_spec(&self, cx: &App) -> FilterSpec {
        let f = &self.form;
        let mut add: Vec<String> = Vec::new();
        let mut remove: Vec<String> = Vec::new();
        if f.skip_inbox {
            remove.push(sys::INBOX.into());
        }
        if f.mark_read {
            remove.push(sys::UNREAD.into());
        }
        if f.star {
            add.push(sys::STARRED.into());
        }
        if let Some(l) = &f.apply_label {
            add.push(l.clone());
        }
        if f.delete {
            add.push(sys::TRASH.into());
        }
        if f.never_spam {
            remove.push(sys::SPAM.into());
        }
        FilterSpec {
            criteria: FilterCriteria {
                from: Self::input_text(&self.from, cx),
                to: Self::input_text(&self.to, cx),
                subject: Self::input_text(&self.subject, cx),
                query: Self::input_text(&self.query, cx),
                negated_query: Self::input_text(&self.negated, cx),
                has_attachment: f.has_attachment.then_some(true),
            },
            actions: FilterActions { add_label_ids: add, remove_label_ids: remove },
        }
    }

    fn reset_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for input in [&self.from, &self.to, &self.subject, &self.query, &self.negated] {
            input.update(cx, |s, cx| s.set_value("", window, cx));
        }
        self.form = Form::default();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.busy {
            return;
        }
        let spec = self.build_spec(cx);
        if let Some(invalid) = filter_spec_validate(&spec, &translate) {
            self.form.error = Some(invalid);
            cx.notify();
            return;
        }
        self.form.busy = true;
        self.form.error = None;
        self.create(spec, window, cx, |this, err, window, cx| {
            this.form.busy = false;
            match err {
                Some(e) => this.form.error = Some(e),
                None => this.reset_form(window, cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    fn block(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(addr) = Self::input_text(&self.block_addr, cx) else { return };
        if self.block_busy {
            return;
        }
        self.block_busy = true;
        self.create(block_filter_for(&addr), window, cx, |this, err, window, cx| {
            this.block_busy = false;
            // Keep the typed address on failure so the user can retry.
            if err.is_none() {
                this.block_addr.update(cx, |s, cx| s.set_value("", window, cx));
            }
            cx.notify();
        });
        cx.notify();
    }
}

impl SelectHost for FiltersPanel {
    fn select_state(&mut self) -> &mut SelectState {
        &mut self.select
    }
}

fn card(p: Palette) -> Div {
    div().rounded(u(10.0)).border_1().border_color(p.hairline_strong).px(u(14.0)).py(u(12.0)).mb(u(8.0)).bg(p.surface)
}

fn sub_heading(text: String, p: Palette) -> Div {
    div().mt(u(20.0)).mb(u(8.0)).text_size(u(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.text2).child(text.to_uppercase())
}

fn labelled_input(label: String, input: &Entity<InputState>, p: Palette) -> Div {
    div().flex().flex_col().gap(u(4.0)).text_size(u(12.0)).text_color(p.text2).child(label).child(Input::new(input))
}

impl FiltersPanel {
    fn confirm_row(&self, question: String, yes_label: String, on_yes: Handler<Self>, p: Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(u(10.0))
            .mt(u(8.0))
            .text_size(u(13.0))
            .text_color(p.text2)
            .child(div().flex_1().child(question))
            .child(outline_pill("confirm-cancel", t("common.cancel"), false, p).on_click(cx.listener(|this, _, _, cx| {
                this.confirm = None;
                cx.notify();
            })))
            .child(outline_pill("confirm-yes", yes_label, false, p).text_color(p.danger).on_click(cx.listener(move |this, _, window, cx| on_yes(this, window, cx))))
    }

    fn render_form(&mut self, user_labels: &[LabelRow], p: Palette, cx: &mut Context<Self>) -> Div {
        if !self.form.open {
            return div().mt(u(12.0)).flex().flex_row().child(outline_pill("filter-new", t("filters.createNew"), false, p).on_click(cx.listener(|this, _, _, cx| {
                this.form.open = true;
                cx.notify();
            })));
        }
        let f = &self.form;
        let check = |id: &'static str, key: &'static str, on: bool, set: fn(&mut Form, bool), cx: &mut Context<Self>| {
            check_row(id, t(key), on, handler(move |this: &mut Self, _, cx| {
                set(&mut this.form, !on);
                cx.notify();
            }), p, cx)
        };
        let label_current = f.apply_label.as_ref().and_then(|id| user_labels.iter().find(|l| &l.id == id)).map_or_else(|| t("filters.action.choose"), |l| l.name.clone());
        let mut label_choices: Vec<Choice<Self>> = vec![Choice::new(t("filters.action.choose"), f.apply_label.is_none(), handler(|this: &mut Self, _, _| this.form.apply_label = None))];
        label_choices.extend(user_labels.iter().map(|l| {
            let id = l.id.clone();
            Choice::new(l.name.clone(), f.apply_label.as_deref() == Some(l.id.as_str()), handler(move |this: &mut Self, _, _| this.form.apply_label = Some(id.clone())))
        }));
        let label_select = select("filter-label", self.select.is_open("filter-label"), label_current, label_choices, false, p, cx);
        let busy = f.busy;
        let error = f.error.clone();
        let (has_attachment, skip_inbox, mark_read, star, delete, never_spam) = (f.has_attachment, f.skip_inbox, f.mark_read, f.star, f.delete, f.never_spam);
        card(p)
            .mt(u(12.0))
            .child(div().mb(u(8.0)).text_size(u(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.text1).child(t("filters.createNew")))
            .child(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap(u(8.0))
                    .child(labelled_input(t("filters.field.from"), &self.from, p))
                    .child(labelled_input(t("filters.field.to"), &self.to, p))
                    .child(labelled_input(t("filters.field.subject"), &self.subject, p))
                    .child(labelled_input(t("filters.field.hasWords"), &self.query, p))
                    .child(labelled_input(t("filters.field.doesntHave"), &self.negated, p))
                    .child(div().flex().items_end().pb(u(8.0)).child(check("f-attach", "filters.field.hasAttachment", has_attachment, |f, v| f.has_attachment = v, cx))),
            )
            .child(div().mt(u(12.0)).mb(u(6.0)).text_size(u(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.text2).child(t("filters.thenDoThis")))
            .child(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap(u(8.0))
                    .child(check("f-skip", "filters.action.skipInbox", skip_inbox, |f, v| f.skip_inbox = v, cx))
                    .child(check("f-read", "filters.action.markRead", mark_read, |f, v| f.mark_read = v, cx))
                    .child(check("f-star", "filters.action.star", star, |f, v| f.star = v, cx))
                    .child(check("f-delete", "filters.action.delete", delete, |f, v| f.delete = v, cx))
                    .child(check("f-spam", "filters.action.neverSpam", never_spam, |f, v| f.never_spam = v, cx))
                    .child(
                        div().flex().flex_row().items_center().gap(u(6.0)).text_size(u(13.0)).text_color(p.text1).child(t("filters.action.applyLabel")).child(label_select),
                    ),
            )
            .children(error.map(|e| div().mt(u(8.0)).text_size(u(13.0)).text_color(p.danger).child(e)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(u(8.0))
                    .mt(u(12.0))
                    .child(
                        outline_pill("filter-create", if busy { t("filters.creating") } else { t("filters.createFilter") }, busy, p)
                            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                    )
                    .child(outline_pill("filter-cancel", t("common.cancel"), false, p).on_click(cx.listener(|this, _, window, cx| {
                        this.reset_form(window, cx);
                        cx.notify();
                    }))),
            )
    }
}

impl Render for FiltersPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.select.begin_frame();
        let p = pal(cx);
        let Some((_, email)) = self.account.clone() else {
            return tab_placeholder(t("placeholder.filters"), p).into_any_element();
        };
        let all_labels: Vec<LabelRow> = self.app.read(cx).labels().to_vec();
        let user_labels: Vec<LabelRow> = all_labels.iter().filter(|l| l.kind == LabelType::User).cloned().collect();

        let mut root = div()
            .flex()
            .flex_col()
            .mt(u(8.0))
            .child(
                div()
                    .pt(u(24.0))
                    .border_t_1()
                    .border_color(p.hairline_strong)
                    .text_size(u(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text2)
                    .child(t("filters.sectionLabel").to_uppercase()),
            )
            .child(div().mt(u(2.0)).mb(u(4.0)).text_size(u(13.0)).text_color(p.text2).child(t_args("common.settingsFor", &[("email", &email)])));
        if self.scope_error {
            root = root.child(reconnect_banner(&email, handler(|this: &mut Self, _, cx| this.reconnect(cx)), p, cx));
        }
        if let Some(e) = self.load_error.clone() {
            root = root.child(card(p).text_size(u(13.0)).text_color(p.danger).child(e));
        }
        let Some(filters) = self.filters.clone() else {
            return root
                .child(
                    card(p)
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(u(8.0))
                        .text_size(u(13.0))
                        .text_color(p.text2)
                        .child(spinner("filters-loading", 14.0, p.text2))
                        .child(t("filters.loading")),
                )
                .into_any_element();
        };

        let blocked: Vec<(String, String)> = filters.iter().filter_map(|f| is_block_filter(f).map(|addr| (f.id.clone(), addr))).collect();
        let listed: Vec<&FilterRow> = filters.iter().filter(|f| is_block_filter(f).is_none()).collect();

        root = root.child(self.render_form(&user_labels, p, cx)).child(sub_heading(t("filters.heading"), p));
        if listed.is_empty() {
            root = root.child(card(p).text_size(u(13.0)).text_color(p.text2).child(t("filters.none")));
        }
        for f in listed {
            let d = filter_describe(f, &all_labels, &translate);
            let fid = f.id.clone();
            let confirming = self.confirm == Some(Confirm::Delete(fid.clone()));
            let ask = fid.clone();
            let del = fid.clone();
            root = root.child(
                card(p)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_start()
                            .gap(u(12.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().text_size(u(13.0)).text_color(p.text1).child(format!("{} {}", t("filters.matches"), d.matches)))
                                    .child(
                                        div()
                                            .mt(u(2.0))
                                            .text_size(u(13.0))
                                            .text_color(p.text2)
                                            .child(format!("{} {}", t("filters.doThis"), if d.actions.is_empty() { t("filters.emptyDash") } else { d.actions })),
                                    ),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("filter-del-{fid}")))
                                    .flex_none()
                                    .p(u(4.0))
                                    .rounded(u(8.0))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.hover))
                                    .tooltip(tooltip(t("filters.deleteFilter")))
                                    .child(icon(ic::TRASH, 18.0).text_color(p.text2))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.confirm = Some(Confirm::Delete(ask.clone()));
                                        cx.notify();
                                    })),
                            ),
                    )
                    .when(confirming, |c| {
                        c.child(self.confirm_row(t("filters.deleteConfirm"), t("filters.deleteFilter"), handler(move |this: &mut Self, window, cx| this.remove(del.clone(), window, cx)), p, cx))
                    }),
            );
        }

        let addr_empty = self.block_addr.read(cx).value().trim().is_empty();
        let block_disabled = self.block_busy || addr_empty;
        root = root
            .child(sub_heading(t("filters.blockedHeading"), p))
            .child(div().mb(u(8.0)).text_size(u(13.0)).text_color(p.text2).child(t_args("filters.blockedDesc", &[("email", &email)])))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(u(8.0))
                    .mb(u(10.0))
                    .child(div().flex_1().child(Input::new(&self.block_addr)))
                    .child(outline_pill("block-address", t("filters.blockAddress"), block_disabled, p).on_click(cx.listener(move |this, _, window, cx| {
                        if !block_disabled {
                            this.block(window, cx);
                        }
                    }))),
            );
        if blocked.is_empty() {
            root = root.child(card(p).text_size(u(13.0)).text_color(p.text2).child(t("filters.noBlocked")));
        }
        for (fid, addr) in blocked {
            let confirming = self.confirm == Some(Confirm::Unblock(fid.clone()));
            let ask = fid.clone();
            let del = fid.clone();
            root = root.child(
                card(p)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(u(12.0))
                            .child(div().flex_1().text_size(u(13.0)).text_color(p.text1).child(addr))
                            .child(outline_pill(SharedString::from(format!("unblock-{fid}")), t("filters.unblock"), false, p).on_click(cx.listener(move |this, _, _, cx| {
                                this.confirm = Some(Confirm::Unblock(ask.clone()));
                                cx.notify();
                            }))),
                    )
                    .when(confirming, |c| {
                        c.child(self.confirm_row(t("filters.unblockConfirm"), t("filters.unblock"), handler(move |this: &mut Self, window, cx| this.remove(del.clone(), window, cx)), p, cx))
                    }),
            );
        }
        root.into_any_element()
    }
}
