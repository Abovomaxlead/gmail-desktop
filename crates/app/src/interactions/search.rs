//! The header search bar (ports `SearchBar.tsx`, `SearchSuggestions.tsx`, `SearchOptions.tsx`).
//!
//! Typing never touches the message list: it only fills the dropdown below the bar with quick-filter
//! chips and a few local matches (`search_local` with a small limit, debounced, newest request wins).
//! The list is replaced only when the user commits: Enter, the "all results" row or the advanced panel
//! run `search_local` + `search_remote` into `MailApp::show_search_results` (local first, remote merged
//! in when it lands, a capped note when Gmail has more). Escape or the clear button restores the view.

use std::collections::HashSet;
use std::time::Duration;

use gn_core::search_query::{
    DATE_WITHIN, SEARCH_SCOPES, SearchFields, build_query, fields_from_query, has_token, toggle_token,
};
use gn_core::ThreadRow;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::ui::{primary_button, text_button, text_field};
use crate::app::MailApp;
use crate::i18n::{t, t_args};
use crate::icon_data as ic;
use crate::logic::short_date;
use crate::theme::{Palette, pal, u};
use crate::views::widgets::{CheckState, checkbox, icon, icon_button, tooltip};

/// Quick filters offered above the suggestions, as Gmail does.
const CHIPS: [(&str, &str); 3] = [
    ("has:attachment", "search.chip.hasAttachment"),
    ("newer_than:7d", "search.chip.last7Days"),
    ("from:me", "search.chip.fromMe"),
];
const SUGGESTION_LIMIT: u32 = 6;
const DEBOUNCE_MS: u64 = 180;

struct OptionInputs {
    from: Entity<InputState>,
    to: Entity<InputState>,
    subject: Entity<InputState>,
    has_words: Entity<InputState>,
    not_words: Entity<InputState>,
}

pub struct SearchBar {
    app: WeakEntity<MailApp>,
    input: Entity<InputState>,
    options: OptionInputs,
    fields: SearchFields,
    /// Last text we know the input holds; separates programmatic `set_value` from typing.
    last_value: String,
    /// Placeholder text last pushed into the input; re-set when the app language changes.
    placeholder: SharedString,
    focused: bool,
    dropdown_open: bool,
    options_open: bool,
    suggestions: Vec<ThreadRow>,
    loading: bool,
    active: Option<usize>,
    /// Only the newest lookup may write state; a slower earlier one is stale.
    request_id: u64,
    debounce: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

impl SearchBar {
    pub fn new(app: WeakEntity<MailApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder: SharedString = t("search.placeholder").into();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder.clone()));
        let make = |window: &mut Window, cx: &mut Context<Self>| cx.new(|cx| InputState::new(window, cx));
        let options = OptionInputs {
            from: make(window, cx),
            to: make(window, cx),
            subject: make(window, cx),
            has_words: make(window, cx),
            not_words: make(window, cx),
        };
        let mut subs = vec![cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, _, cx| match ev {
            InputEvent::Change => this.on_input_change(cx),
            InputEvent::Focus => {
                this.focused = true;
                if !this.value(cx).trim().is_empty() && !this.options_open {
                    this.dropdown_open = true;
                    if this.suggestions.is_empty() {
                        let v = this.value(cx);
                        this.suggest(&v, cx);
                    }
                }
                cx.notify();
            }
            InputEvent::Blur => {
                this.focused = false;
                cx.notify();
            }
            InputEvent::PressEnter { .. } => {}
        })];
        // The panel's fields mirror into `fields` as they are typed.
        for state in [&options.from, &options.to, &options.subject, &options.has_words, &options.not_words] {
            subs.push(cx.subscribe_in(state, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.read_fields(cx);
                }
            }));
        }
        Self {
            app,
            input,
            options,
            fields: SearchFields::default(),
            last_value: String::new(),
            placeholder,
            focused: false,
            dropdown_open: false,
            options_open: false,
            suggestions: Vec::new(),
            loading: false,
            active: None,
            request_id: 0,
            debounce: None,
            _subs: subs,
        }
    }

    fn value(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    fn set_value(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.last_value = value.to_string();
        self.input.update(cx, |s, cx| s.set_value(value, window, cx));
    }

    /// Focuses the input (the `/` shortcut).
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.input.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    }

    /// Whether the input or any field of the options panel holds focus.
    pub fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.input.read(cx).focus_handle(cx).is_focused(window)
            || (self.options_open
                && [&self.options.from, &self.options.to, &self.options.subject, &self.options.has_words, &self.options.not_words]
                    .iter()
                    .any(|s| s.read(cx).focus_handle(cx).is_focused(window)))
    }

    fn on_input_change(&mut self, cx: &mut Context<Self>) {
        let v = self.value(cx);
        if v == self.last_value {
            return;
        }
        self.last_value = v.clone();
        self.active = None;
        self.dropdown_open = !v.trim().is_empty();
        if self.dropdown_open {
            self.options_open = false;
        }
        self.suggest(&v, cx);
        cx.notify();
    }

    /// Debounced local lookup for the dropdown; never changes the current view.
    fn suggest(&mut self, v: &str, cx: &mut Context<Self>) {
        self.debounce = None;
        let q = v.trim().to_string();
        let target = self.app.read_with(cx, |a, _| (a.backend().clone(), a.active_account())).ok();
        let (Some((backend, Some(account))), false) = (target, q.is_empty()) else {
            self.request_id += 1;
            self.suggestions.clear();
            self.loading = false;
            return;
        };
        self.loading = true;
        self.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(DEBOUNCE_MS)).await;
            let Ok(id) = this.update(cx, |this, _| {
                this.request_id += 1;
                this.request_id
            }) else {
                return;
            };
            let rows = cx.background_spawn(async move { backend.search_local(account, &q, Some(SUGGESTION_LIMIT)) }).await;
            this.update(cx, |this, cx| {
                if id != this.request_id {
                    return;
                }
                this.suggestions = rows.unwrap_or_default().into_iter().take(SUGGESTION_LIMIT as usize).collect();
                this.loading = false;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Empties the box and returns to the previous view. Leaves the options panel as it is, so its
    /// Clear button can reset the fields without closing.
    fn reset_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.debounce = None;
        self.request_id += 1;
        self.set_value("", window, cx);
        self.suggestions.clear();
        self.loading = false;
        self.active = None;
        self.dropdown_open = false;
        self.app.update(cx, |app, cx| app.clear_search(cx)).ok();
        cx.notify();
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_query(window, cx);
        self.options_open = false;
    }

    /// Commits `query`: switches the list to a search view and fills it from the local store, then
    /// merges in what Gmail returns.
    pub fn submit(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        let q = query.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.debounce = None;
        self.request_id += 1;
        self.set_value(&q, window, cx);
        self.dropdown_open = false;
        self.options_open = false;
        self.active = None;
        window.blur(cx);
        cx.notify();
        let Ok((backend, Some(account))) = self.app.read_with(cx, |a, _| (a.backend().clone(), a.active_account())) else { return };
        self.app.update(cx, |app, cx| app.show_search_results(q.clone(), Vec::new(), true, cx)).ok();
        cx.spawn(async move |this, cx| {
            let (b, q1) = (backend.clone(), q.clone());
            let local = cx.background_spawn(async move { b.search_local(account, &q1, None) }).await;
            let local = local.unwrap_or_else(|e| {
                log::error!("local search failed: {e:#}");
                Vec::new()
            });
            let Some(app) = this.read_with(cx, |this, _| this.app.clone()).ok() else { return };
            let current = |app: &MailApp| app.active_account() == Some(account) && matches!(app.view(), gn_core::view::View::Search { query } if *query == q);
            let (q2, l2) = (q.clone(), local.clone());
            app.update(cx, |app, cx| {
                if current(app) {
                    app.show_search_results(q2, l2, true, cx);
                }
            })
            .ok();
            let (b, q3) = (backend, q.clone());
            let remote = cx.background_spawn(async move { b.search_remote(account, &q3) }).await;
            app.update(cx, |app, cx| {
                if !current(app) {
                    return;
                }
                match remote {
                    Ok(remote) => {
                        let seen: HashSet<&str> = local.iter().map(|t| t.id.as_str()).collect();
                        let extra: Vec<ThreadRow> = remote.threads.iter().filter(|t| !seen.contains(t.id.as_str())).cloned().collect();
                        let merged: Vec<ThreadRow> = local.iter().cloned().chain(extra).collect();
                        app.show_search_results(q.clone(), merged, false, cx);
                        // Say so rather than presenting a truncated result set as complete.
                        if remote.capped {
                            app.toast(t("toast.searchCapped"), cx);
                        }
                    }
                    Err(e) => {
                        log::error!("remote search failed: {e:#}");
                        app.show_search_results(q.clone(), local, false, cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn pick(&mut self, thread_id: String, cx: &mut Context<Self>) {
        self.dropdown_open = false;
        self.active = None;
        self.app
            .update(cx, |app, cx| {
                if let Some(account) = app.active_account() {
                    app.open_thread(account, thread_id, cx);
                }
            })
            .ok();
        cx.notify();
    }

    fn toggle_chip(&mut self, token: &str, window: &mut Window, cx: &mut Context<Self>) {
        let next = toggle_token(&self.value(cx), token);
        self.set_value(&next, window, cx);
        self.active = None;
        self.suggest(&next, cx);
        self.focus(window, cx);
        cx.notify();
    }

    // --- advanced panel ----------------------------------------------------------------------------

    fn open_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fields = fields_from_query(&self.value(cx));
        let o = &self.options;
        for (state, text) in [
            (&o.from, &fields.from),
            (&o.to, &fields.to),
            (&o.subject, &fields.subject),
            (&o.has_words, &fields.has_words),
            (&o.not_words, &fields.not_words),
        ] {
            state.update(cx, |s, cx| s.set_value(text.as_str(), window, cx));
        }
        self.fields = fields;
        self.options_open = true;
        self.dropdown_open = false;
        let handle = self.options.from.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    }

    fn read_fields(&mut self, cx: &App) {
        let o = &self.options;
        self.fields.from = o.from.read(cx).value().to_string();
        self.fields.to = o.to.read(cx).value().to_string();
        self.fields.subject = o.subject.read(cx).value().to_string();
        self.fields.has_words = o.has_words.read(cx).value().to_string();
        self.fields.not_words = o.not_words.read(cx).value().to_string();
    }

    fn submit_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_fields(cx);
        let built = build_query(&self.fields);
        if built.is_empty() {
            self.reset_query(window, cx);
        } else {
            self.submit(&built, window, cx);
        }
        self.options_open = false;
        cx.notify();
    }

    fn reset_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fields = SearchFields::default();
        let o = &self.options;
        for state in [&o.from, &o.to, &o.subject, &o.has_words, &o.not_words] {
            state.update(cx, |s, cx| s.set_value("", window, cx));
        }
        self.reset_query(window, cx);
    }

    /// Keys while the bar (or its panel) has focus. Returns whether the key was consumed.
    pub fn on_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = ks.key.as_str();
        if self.options_open {
            return match key {
                "enter" => {
                    self.submit_options(window, cx);
                    true
                }
                "escape" => {
                    self.options_open = false;
                    cx.notify();
                    true
                }
                _ => false,
            };
        }
        let n = self.suggestions.len();
        match key {
            "down" if self.dropdown_open && n > 0 => {
                self.active = match self.active {
                    Some(i) if i + 1 < n => Some(i + 1),
                    Some(_) => None,
                    None => Some(0),
                };
            }
            "up" if self.dropdown_open && n > 0 => {
                self.active = match self.active {
                    None => Some(n - 1),
                    Some(0) => None,
                    Some(i) => Some(i - 1),
                };
            }
            "enter" if !self.value(cx).trim().is_empty() => {
                match self.active.and_then(|i| self.suggestions.get(i)).map(|s| s.id.clone()) {
                    Some(id) => self.pick(id, cx),
                    None => {
                        let v = self.value(cx);
                        self.submit(&v, window, cx);
                    }
                }
            }
            // Step back out: the dropdown first, then the query.
            "escape" => {
                if self.dropdown_open {
                    self.dropdown_open = false;
                } else {
                    self.clear(window, cx);
                }
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    // --- rendering ---------------------------------------------------------------------------------

    fn render_dropdown(&mut self, query: String, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let value = self.value(cx);
        let chips = CHIPS.iter().map(|(token, key)| {
            let active = has_token(&value, token);
            let token = *token;
            div()
                .id(SharedString::from(format!("chip-{token}")))
                .px(u(12.0))
                .py(u(6.0))
                .rounded_full()
                .border_1()
                .text_size(u(13.0))
                .cursor_pointer()
                .map(|d| {
                    if active {
                        d.border_color(p.accent).bg(p.accent_soft).text_color(p.accent)
                    } else {
                        d.border_color(p.hairline_strong).text_color(p.text1).hover(move |s| s.bg(p.hover))
                    }
                })
                .child(t(key))
                .on_click(cx.listener(move |this, _, window, cx| this.toggle_chip(token, window, cx)))
        });
        let rows = self.suggestions.iter().enumerate().map(|(i, s)| {
            let id = s.id.clone();
            div()
                .id(SharedString::from(format!("sugg-{}", s.id)))
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(u(12.0))
                .px(u(16.0))
                .py(u(8.0))
                .border_t_1()
                .border_color(p.hairline)
                .cursor_pointer()
                .hover(move |st| st.bg(p.hover))
                .when(self.active == Some(i), |d| d.bg(p.hover))
                .child(icon(ic::PANE_MAIL, 20.0).text_color(p.text2))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .truncate()
                                .text_size(u(13.0))
                                .when(s.unread, |d| d.font_weight(FontWeight::SEMIBOLD))
                                .child(if s.subject.is_empty() { t("common.noSubject") } else { s.subject.clone() }),
                        )
                        .child(div().truncate().text_size(u(12.0)).text_color(p.text2).child(s.participants.clone())),
                )
                .child(div().flex_none().text_size(u(12.0)).text_color(p.text2).child(short_date(s.last_message_at)))
                .on_click(cx.listener(move |this, _, _, cx| this.pick(id.clone(), cx)))
        });
        let q_submit = query.clone();
        let all_results = div()
            .id("sugg-all")
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(u(12.0))
            .px(u(16.0))
            .py(u(10.0))
            .border_t_1()
            .border_color(p.hairline)
            .cursor_pointer()
            .hover(move |s| s.bg(p.hover))
            .child(icon(ic::SEARCH, 20.0).text_color(p.text2))
            .child(div().min_w_0().flex_1().truncate().text_size(u(13.0)).child(t_args("search.allResults", &[("query", &query)])))
            .child(
                div()
                    .flex_none()
                    .text_size(u(12.0))
                    .text_color(p.text2)
                    .child(t(if self.loading { "search.searching" } else { "search.pressEnter" })),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.submit(&q_submit, window, cx)));
        let none = !self.loading && self.suggestions.is_empty();
        div()
            .id("search-dropdown")
            .absolute()
            .top_full()
            .left_0()
            .w_full()
            .pb(u(4.0))
            .rounded_b(u(8.0))
            .overflow_hidden()
            .bg(p.surface)
            .text_color(p.text1)
            .shadow_lg()
            .occlude()
            .child(div().flex().flex_row().flex_wrap().gap(u(8.0)).px(u(16.0)).py(u(12.0)).children(chips))
            .children(rows)
            .child(all_results)
            .when(none, |d| {
                d.child(
                    div()
                        .px(u(16.0))
                        .py(u(8.0))
                        .border_t_1()
                        .border_color(p.hairline)
                        .text_size(u(12.0))
                        .text_color(p.text2)
                        .child(t("search.noLocalMatch")),
                )
            })
    }

    fn option_row(&self, label: String, field: impl IntoElement, p: Palette) -> Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(u(12.0))
            .py(u(4.0))
            .child(div().w(u(124.0)).flex_none().text_size(u(13.0)).text_color(p.text2).flex().justify_end().child(label))
            .child(div().min_w_0().flex_1().child(field))
    }

    /// A single-choice pill group (the native `<select>` of the TS panel).
    fn pills(
        &self,
        group: &'static str,
        choices: Vec<(String, String)>,
        current: String,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div().flex().flex_row().flex_wrap().gap(u(6.0)).children(choices.into_iter().map(move |(value, label)| {
            let selected = value == current;
            let v = value.clone();
            div()
                .id(SharedString::from(format!("{group}-{value}")))
                .px(u(10.0))
                .py(u(4.0))
                .rounded_full()
                .border_1()
                .text_size(u(12.0))
                .cursor_pointer()
                .map(|d| {
                    if selected {
                        d.border_color(p.accent).bg(p.accent_soft).text_color(p.accent)
                    } else {
                        d.border_color(p.hairline_strong).text_color(p.text1).hover(move |s| s.bg(p.hover))
                    }
                })
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if group == "scope" {
                        this.fields.scope = v.clone();
                    } else {
                        this.fields.within = v.clone();
                    }
                    cx.notify();
                }))
        })).into_any_element()
    }

    fn render_options(&mut self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let scope_choices: Vec<(String, String)> = std::iter::once((String::new(), t("searchOptions.scope.anywhere")))
            .chain(SEARCH_SCOPES.iter().map(|s| (s.to_string(), t(&format!("searchOptions.scope.{s}")))))
            .collect();
        let within_choices: Vec<(String, String)> = std::iter::once((String::new(), t("searchOptions.within.any")))
            .chain(DATE_WITHIN.iter().map(|d| (d.to_string(), t(&format!("searchOptions.within.{d}")))))
            .collect();
        let flag = |id: &'static str, label: String, on: bool, cx: &mut Context<Self>, set: fn(&mut SearchFields, bool)| {
            div()
                .id(id)
                .flex()
                .flex_row()
                .items_center()
                .gap(u(6.0))
                .text_size(u(13.0))
                .cursor_pointer()
                .child(checkbox(if on { CheckState::Checked } else { CheckState::Unchecked }, p))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let cur = match id {
                        "opt-attach" => this.fields.has_attachment,
                        "opt-unread" => this.fields.unread,
                        _ => this.fields.starred,
                    };
                    set(&mut this.fields, !cur);
                    cx.notify();
                }))
        };
        let (scope, within) = (self.fields.scope.clone(), self.fields.within.clone());
        let attach = flag("opt-attach", t("searchOptions.hasAttachment"), self.fields.has_attachment, cx, |f, v| f.has_attachment = v);
        let unread = flag("opt-unread", t("searchOptions.unread"), self.fields.unread, cx, |f, v| f.unread = v);
        let starred = flag("opt-starred", t("searchOptions.starred"), self.fields.starred, cx, |f, v| f.starred = v);
        let o = &self.options;
        let rows = [
            self.option_row(t("searchOptions.from"), text_field(&o.from), p),
            self.option_row(t("searchOptions.to"), text_field(&o.to), p),
            self.option_row(t("searchOptions.subject"), text_field(&o.subject), p),
            self.option_row(t("searchOptions.hasWords"), text_field(&o.has_words), p),
            self.option_row(t("searchOptions.notWords"), text_field(&o.not_words), p),
        ];
        let scope_pills = self.pills("scope", scope_choices, scope, p, cx);
        let within_pills = self.pills("within", within_choices, within, p, cx);
        div()
            .id("search-options")
            .absolute()
            .top_full()
            .left_0()
            .w_full()
            .px(u(16.0))
            .pt(u(12.0))
            .pb(u(12.0))
            .rounded_b(u(8.0))
            .bg(p.surface)
            .text_color(p.text1)
            .shadow_lg()
            .occlude()
            .children(rows)
            .child(self.option_row(t("searchOptions.scope"), scope_pills, p))
            .child(self.option_row(t("searchOptions.within"), within_pills, p))
            .child(div().flex().flex_row().flex_wrap().items_center().gap(u(16.0)).py(u(8.0)).pl(u(136.0)).child(attach).child(unread).child(starred))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(u(8.0))
                    .pt(u(4.0))
                    .child(
                        text_button("opt-reset", t("searchOptions.reset"), p.text2, p)
                            .on_click(cx.listener(|this, _, window, cx| this.reset_options(window, cx))),
                    )
                    .child(
                        primary_button("opt-submit", t("searchOptions.submit"), true, p)
                            .on_click(cx.listener(|this, _, window, cx| this.submit_options(window, cx))),
                    ),
            )
    }
}

impl Render for SearchBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The input is built before settings load, so follow the language the shell switched to.
        let placeholder: SharedString = t("search.placeholder").into();
        if placeholder != self.placeholder {
            self.placeholder = placeholder.clone();
            self.input.update(cx, |input, cx| input.set_placeholder(placeholder, window, cx));
        }
        let p = pal(cx);
        let value = self.value(cx);
        let has_query = !value.is_empty();
        let bar_active = self.focused || has_query;
        let panel_open = self.options_open || (self.dropdown_open && has_query);
        let options_open = self.options_open;
        let panel: Option<AnyElement> = if options_open {
            Some(deferred(self.render_options(p, cx)).with_priority(20).into_any_element())
        } else if self.dropdown_open && has_query {
            Some(deferred(self.render_dropdown(value.trim().to_string(), p, cx)).with_priority(20).into_any_element())
        } else {
            None
        };
        div()
            .id("search-bar")
            .relative()
            .w_full()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.dropdown_open || this.options_open {
                    this.dropdown_open = false;
                    this.options_open = false;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .h(u(48.0))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(10.0))
                    .pl(u(12.0))
                    .pr(u(8.0))
                    .map(|d| if panel_open { d.rounded_t(u(8.0)) } else { d.rounded(u(8.0)) })
                    .map(|d| if bar_active || panel_open { d.bg(p.surface).shadow_md() } else { d.bg(p.surface_raised) })
                    .child(
                        icon_button("search-go", ic::SEARCH, 32.0, 20.0, p.text2, p).on_click(cx.listener(|this, _, window, cx| {
                            let v = this.value(cx);
                            if v.is_empty() { this.focus(window, cx) } else { this.submit(&v, window, cx) }
                        })),
                    )
                    .child(div().min_w_0().flex_1().text_size(u(16.0)).child(text_field(&self.input).appearance(false).bordered(false).focus_bordered(false)))
                    .when(has_query, |d| {
                        d.child(
                            icon_button("search-clear", ic::CLOSE, 36.0, 20.0, p.text2, p)
                                .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx))),
                        )
                    })
                    .child(
                        icon_button("search-options", ic::SLIDERS, 36.0, 20.0, if options_open { p.accent } else { p.text2 }, p)
                            .tooltip(tooltip(t(if options_open { "searchOptions.close" } else { "search.options" })))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.dropdown_open = false;
                                if this.options_open {
                                    this.options_open = false;
                                } else {
                                    this.open_options(window, cx);
                                }
                                cx.notify();
                            })),
                    ),
            )
            .children(panel)
    }
}
