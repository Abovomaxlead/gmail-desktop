//! The composer's To/Cc/Bcc field (port of `RecipientField.tsx`): committed addresses are chips, the
//! text being typed is a single-line input, and a debounced autocomplete dropdown merges local contact
//! history (`suggest_contacts`) with the organisation directory (`search_directory`) through
//! `gn_core::merge_suggestions`, with avatars from `avatar_get`.
//!
//! * Typing `,` or `;`, pressing Enter (with no suggestion highlighted), leaving the field or pasting a
//!   list commits the typed text as chips; Backspace on an empty input removes the last chip. A chip
//!   without an `@` is drawn in the danger colour: it is kept, never silently dropped.
//! * Suggestions appear after two characters, 150 ms after the last keystroke. Two phases, both guarded
//!   by a request counter (latest keystroke wins): local history renders the moment it arrives, never
//!   held back by the directory's worst case, then the merged list replaces it. `merge_suggestions`
//!   only appends below the local rows, so the highlight index stays valid across phases.
//! * Up/Down move the highlight, Enter/Tab accept, Escape closes.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use gn_core::address::{display_name, email_of, format_address};
use gn_core::merge_suggestions::merge_suggestions;
use gn_core::{ContactSuggestion, MailBackend};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::draft::parse_recipients;
use super::ui::{avatar, menu_surface};
use crate::html_render::render::image_from_bytes;
use crate::icon_data as ic;
use crate::theme::{Palette, pal, u};
use crate::views::widgets::icon;

const DEBOUNCE_MS: u64 = 150;
const MIN_QUERY_CHARS: usize = 2;

/// What a field tells its composer.
pub enum RecipientEvent {
    /// Chips or the typed text changed (schedules an autosave).
    Changed,
}

pub struct RecipientField {
    backend: Arc<dyn MailBackend>,
    account_id: i64,
    placeholder: String,
    input: Entity<InputState>,
    chips: Vec<String>,
    suggestions: Vec<ContactSuggestion>,
    photos: HashMap<String, Option<Arc<Image>>>,
    photo_requested: HashSet<String>,
    open: bool,
    highlight: usize,
    seq: u64,
    debounce: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<RecipientEvent> for RecipientField {}

/// A chip's visible label: the display name when there is one, else the address.
pub fn chip_label(addr: &str) -> String {
    display_name(addr)
}

/// A chip that cannot be an address is drawn as invalid.
pub fn chip_is_valid(addr: &str) -> bool {
    let email = email_of(addr);
    let mut parts = email.splitn(2, '@');
    matches!((parts.next(), parts.next()), (Some(l), Some(d)) if !l.is_empty() && !d.is_empty() && !email.contains(char::is_whitespace))
}

/// The header form of a suggestion: `Name <email>` or the bare email.
pub fn suggestion_address(c: &ContactSuggestion) -> String {
    format_address(c.name.as_deref(), &c.email)
}

impl RecipientField {
    pub fn new(
        backend: Arc<dyn MailBackend>,
        account_id: i64,
        placeholder: String,
        initial: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder.clone()));
        let mut subs = Vec::new();
        subs.push(cx.subscribe_in(&input, window, |this: &mut Self, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => this.on_input_changed(window, cx),
            InputEvent::PressEnter { .. } => this.on_enter(window, cx),
            InputEvent::Blur => this.on_blur(window, cx),
            InputEvent::Focus => {}
        }));
        let mut field = Self {
            backend,
            account_id,
            placeholder,
            input,
            chips: initial,
            suggestions: Vec::new(),
            photos: HashMap::new(),
            photo_requested: HashSet::new(),
            open: false,
            highlight: 0,
            seq: 0,
            debounce: None,
            _subs: subs,
        };
        field.sync_placeholder(window, cx);
        field
    }

    /// Every address: the chips plus whatever is typed but not yet committed.
    pub fn addresses(&self, cx: &App) -> Vec<String> {
        let mut out = self.chips.clone();
        out.extend(parse_recipients(&self.input.read(cx).value()));
        out
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let handle = self.input.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    }

    fn sync_placeholder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = if self.chips.is_empty() { self.placeholder.clone() } else { String::new() };
        self.input.update(cx, |s, cx| s.set_placeholder(text, window, cx));
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(RecipientEvent::Changed);
        cx.notify();
    }

    fn add_chips(&mut self, entries: Vec<String>) {
        for e in entries {
            let key = email_of(&e);
            if !self.chips.iter().any(|c| email_of(c) == key) {
                self.chips.push(e);
            }
        }
    }

    fn on_input_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.input.read(cx).value().to_string();
        // A separator commits everything before it; the rest stays in the field as the next token.
        let split_at = value.rfind([',', ';', '\n']);
        let token = match split_at {
            Some(i) => {
                let done = parse_recipients(&value[..=i]);
                let rest = value[i + 1..].trim_start().to_string();
                self.add_chips(done);
                self.input.update(cx, |s, cx| s.set_value(rest.clone(), window, cx));
                self.sync_placeholder(window, cx);
                rest
            }
            None => value,
        };
        self.run_query(token, cx);
        self.changed(cx);
    }

    fn commit_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.input.read(cx).value().to_string();
        let entries = parse_recipients(&value);
        if entries.is_empty() && value.trim().is_empty() {
            return;
        }
        self.add_chips(entries);
        self.input.update(cx, |s, cx| s.set_value("", window, cx));
        self.close_suggestions(cx);
        self.sync_placeholder(window, cx);
        self.changed(cx);
    }

    fn on_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open && let Some(s) = self.suggestions.get(self.highlight).cloned() {
            self.accept(&s, window, cx);
        } else {
            self.commit_pending(window, cx);
        }
    }

    fn on_blur(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_pending(window, cx);
    }

    fn remove_chip(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index < self.chips.len() {
            self.chips.remove(index);
            self.sync_placeholder(window, cx);
            self.changed(cx);
        }
    }

    fn accept(&mut self, s: &ContactSuggestion, window: &mut Window, cx: &mut Context<Self>) {
        self.add_chips(vec![suggestion_address(s)]);
        self.input.update(cx, |st, cx| st.set_value("", window, cx));
        self.close_suggestions(cx);
        self.sync_placeholder(window, cx);
        self.focus(window, cx);
        self.changed(cx);
    }

    /// Dismisses the dropdown and discards any in-flight request.
    fn close_suggestions(&mut self, cx: &mut Context<Self>) {
        self.seq += 1;
        self.debounce = None;
        self.open = false;
        self.suggestions.clear();
        cx.notify();
    }

    fn run_query(&mut self, query: String, cx: &mut Context<Self>) {
        let trimmed = query.trim().to_string();
        if trimmed.chars().count() < MIN_QUERY_CHARS {
            self.close_suggestions(cx);
            return;
        }
        self.seq += 1;
        let seq = self.seq;
        let (backend, account) = (self.backend.clone(), self.account_id);
        self.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(DEBOUNCE_MS)).await;
            let (b1, q1) = (backend.clone(), trimmed.clone());
            let local_task = cx.background_spawn(async move { b1.suggest_contacts(account, &q1) });
            let (b2, q2) = (backend, trimmed);
            let directory_task = cx.background_spawn(async move { b2.search_directory(account, &q2).unwrap_or_default() });
            let local = local_task.await.unwrap_or_default();
            let phase_one = local.clone();
            let alive = this.update(cx, |this, cx| {
                if this.seq != seq {
                    return;
                }
                this.set_suggestions(phase_one, true, cx);
            });
            if alive.is_err() {
                return;
            }
            let directory = directory_task.await;
            this.update(cx, |this, cx| {
                if this.seq != seq {
                    return;
                }
                let merged = merge_suggestions(&local, &directory);
                this.set_suggestions(merged, false, cx);
            })
            .ok();
        }));
    }

    fn set_suggestions(&mut self, rows: Vec<ContactSuggestion>, reset_highlight: bool, cx: &mut Context<Self>) {
        if reset_highlight || self.highlight >= rows.len() {
            self.highlight = 0;
        }
        self.open = !rows.is_empty();
        self.suggestions = rows;
        self.fetch_photos(cx);
        cx.notify();
    }

    fn fetch_photos(&mut self, cx: &mut Context<Self>) {
        let urls: Vec<String> = self
            .suggestions
            .iter()
            .filter_map(|s| s.photo_url.clone())
            .filter(|u| !u.is_empty() && !self.photo_requested.contains(u))
            .collect();
        for url in urls {
            self.photo_requested.insert(url.clone());
            let (backend, account) = (self.backend.clone(), self.account_id);
            let key = url.clone();
            cx.spawn(async move |this, cx| {
                let bytes = cx.background_spawn(async move { backend.avatar_get(account, &url) }).await;
                let image = bytes.ok().flatten().and_then(|a| image_from_bytes(a.bytes));
                this.update(cx, |this, cx| {
                    this.photos.insert(key, image);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let n = self.suggestions.len();
        if self.open && n > 0 {
            match key {
                "down" => {
                    self.highlight = (self.highlight + 1) % n;
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                "up" => {
                    self.highlight = (self.highlight + n - 1) % n;
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                "tab" => {
                    if let Some(s) = self.suggestions.get(self.highlight).cloned() {
                        self.accept(&s, window, cx);
                        cx.stop_propagation();
                        return;
                    }
                }
                "escape" => {
                    self.close_suggestions(cx);
                    cx.stop_propagation();
                    return;
                }
                _ => {}
            }
        }
        if key == "backspace" && self.input.read(cx).value().is_empty() && !self.chips.is_empty() {
            let last = self.chips.len() - 1;
            self.remove_chip(last, window, cx);
            cx.stop_propagation();
        }
    }

    fn render_chip(&self, index: usize, addr: &str, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let valid = chip_is_valid(addr);
        let label = chip_label(addr);
        let color = if valid { p.text1 } else { p.danger };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(u(4.0))
            .h(u(24.0))
            .pl(u(10.0))
            .pr(u(4.0))
            .rounded_full()
            .border_1()
            .border_color(if valid { p.hairline_strong } else { p.danger })
            .text_size(u(13.0))
            .text_color(color)
            .max_w(u(260.0))
            .child(div().min_w_0().truncate().child(label))
            .child(
                div()
                    .id(SharedString::from(format!("chip-x-{index}")))
                    .size(u(16.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.hover))
                    .child(icon(ic::CLOSE, 12.0).text_color(p.text2))
                    .on_click(cx.listener(move |this, _, window, cx| this.remove_chip(index, window, cx))),
            )
    }

    fn render_dropdown(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows: Vec<AnyElement> = self
            .suggestions
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let photo = s.photo_url.as_ref().and_then(|u| self.photos.get(u)).cloned().flatten();
                let initial = s.name.as_deref().unwrap_or(&s.email).chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
                let picked = s.clone();
                div()
                    .id(SharedString::from(format!("sugg-{i}")))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(8.0))
                    .px(u(12.0))
                    .py(u(6.0))
                    .cursor_pointer()
                    .when(i == self.highlight, |d| d.bg(p.hover))
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if this.highlight != i {
                            this.highlight = i;
                            cx.notify();
                        }
                    }))
                    .child(avatar(32.0, &s.email, initial, photo))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .when_some(s.name.clone(), |d, n| d.child(div().text_size(u(13.0)).truncate().child(n)))
                            .child(div().text_size(u(12.0)).text_color(p.text2).truncate().child(s.email.clone())),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.accept(&picked, window, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .into_any_element()
            })
            .collect();
        menu_surface(p).absolute().top(u(30.0)).left_0().right_0().py(u(4.0)).children(rows)
    }
}

impl Render for RecipientField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let chips: Vec<AnyElement> = self.chips.clone().iter().enumerate().map(|(i, c)| self.render_chip(i, c, p, cx).into_any_element()).collect();
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(u(4.0))
            .text_size(u(14.0))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| this.on_key(ev, window, cx)))
            .children(chips)
            .child(div().flex_1().min_w(u(120.0)).child(Input::new(&self.input).appearance(false).bordered(false).focus_bordered(false)))
            .when(self.open && !self.suggestions.is_empty(), |d| d.child(deferred(self.render_dropdown(p, cx)).with_priority(8)))
    }
}

#[cfg(test)]
mod tests {
    use super::{ContactSuggestion, chip_is_valid, chip_label, suggestion_address};

    #[test]
    fn chip_validity() {
        assert!(chip_is_valid("a@b.com"));
        assert!(chip_is_valid("Ada <ada@x.org>"));
        assert!(chip_is_valid("me@localhost"));
        assert!(!chip_is_valid("bob"));
        assert!(!chip_is_valid("@x.com"));
        assert!(!chip_is_valid("a b@x.com"));
    }

    #[test]
    fn suggestion_header_form() {
        let c = |name: Option<&str>, email: &str| ContactSuggestion {
            email: email.into(),
            name: name.map(str::to_string),
            count: 1,
            last_used_at: 0,
            photo_url: None,
        };
        assert_eq!(suggestion_address(&c(Some("Ada"), "a@x.com")), "Ada <a@x.com>");
        assert_eq!(suggestion_address(&c(None, "a@x.com")), "a@x.com");
        assert_eq!(suggestion_address(&c(Some("Doe, John"), "j@x.com")), "\"Doe, John\" <j@x.com>");
    }

    #[test]
    fn chip_labels_prefer_the_name() {
        assert_eq!(chip_label("Ada Lovelace <ada@x.com>"), "Ada Lovelace");
        assert_eq!(chip_label("ada@x.com"), "ada@x.com");
    }
}
