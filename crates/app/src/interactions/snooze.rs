//! The snooze picker opened from a row's hover snooze button: the three presets of
//! `gn_core::snooze_presets` (later today, tomorrow, next week) plus a custom date/time entry. Opens
//! as a small popover at the button; arrows/Enter/Escape work from the keyboard.

use chrono::{Local, NaiveDate, NaiveTime, TimeZone};
use gn_core::context_menu::flip_menu_position;
use gn_core::snooze_presets::{SnoozePreset, snooze_presets};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::overlay::{Overlay, OverlayEvent};
use super::ui::{primary_button, scrim, text_button, text_field};
use crate::i18n::t;
use crate::icon_data as ic;
use crate::theme::{pal, u};
use crate::views::widgets::icon;

const W: f32 = 240.0;
const PRESETS_H: f32 = 170.0;
const CUSTOM_H: f32 = 330.0;

/// Epoch-ms of a local `YYYY-MM-DD` + `HH:MM`, only when it lies after `now_ms`.
pub fn parse_custom_time(date: &str, time: &str, now_ms: i64) -> Option<i64> {
    let d = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d").ok()?;
    let tm = NaiveTime::parse_from_str(time.trim(), "%H:%M").ok()?;
    let at = Local.from_local_datetime(&d.and_time(tm)).earliest()?.timestamp_millis();
    (at > now_ms).then_some(at)
}

pub struct SnoozePicker {
    origin: Point<Pixels>,
    presets: [SnoozePreset; 3],
    custom: bool,
    date: Entity<InputState>,
    time: Entity<InputState>,
    error: bool,
    active: usize,
    _subs: Vec<Subscription>,
}

impl SnoozePicker {
    pub fn new(origin: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let now = chrono::Local::now().timestamp_millis();
        let presets = snooze_presets(now);
        let date = cx.new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD"));
        let time = cx.new(|cx| InputState::new(window, cx).placeholder("HH:MM"));
        let subs = [&date, &time]
            .into_iter()
            .map(|s| {
                cx.subscribe(s, |this: &mut Self, _, ev: &InputEvent, cx| match ev {
                    InputEvent::PressEnter { .. } => this.save_custom(cx),
                    InputEvent::Change => {
                        this.error = false;
                        cx.notify();
                    }
                    _ => {}
                })
            })
            .collect();
        Self { origin, presets, custom: false, date, time, error: false, active: 0, _subs: subs }
    }

    fn open_custom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.custom = true;
        let tomorrow = chrono::DateTime::from_timestamp_millis(self.presets[1].at).unwrap_or_default().with_timezone(&Local);
        self.date.update(cx, |s, cx| s.set_value(tomorrow.format("%Y-%m-%d").to_string(), window, cx));
        self.time.update(cx, |s, cx| s.set_value(tomorrow.format("%H:%M").to_string(), window, cx));
        let handle = self.date.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    fn save_custom(&mut self, cx: &mut Context<Self>) {
        let (d, tm) = (self.date.read(cx).value(), self.time.read(cx).value());
        match parse_custom_time(&d, &tm, chrono::Local::now().timestamp_millis()) {
            Some(at) => cx.emit(OverlayEvent::Done(at)),
            None => {
                self.error = true;
                cx.notify();
            }
        }
    }
}

impl EventEmitter<OverlayEvent<i64>> for SnoozePicker {}

impl Overlay for SnoozePicker {
    fn on_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match ks.key.as_str() {
            "escape" => {
                if self.custom {
                    self.custom = false;
                } else {
                    cx.emit(OverlayEvent::Dismiss);
                }
            }
            "down" if !self.custom => self.active = (self.active + 1) % 4,
            "up" if !self.custom => self.active = (self.active + 3) % 4,
            "enter" if !self.custom => match self.presets.get(self.active) {
                Some(p) => cx.emit(OverlayEvent::Done(p.at)),
                None => self.open_custom(window, cx),
            },
            "enter" => self.save_custom(cx),
            _ => return false,
        }
        cx.notify();
        true
    }
}

impl Render for SnoozePicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let rem = window.rem_size() / px(16.0);
        let view = window.viewport_size();
        let pos = flip_menu_position(
            f32::from(self.origin.x),
            f32::from(self.origin.y),
            W * rem,
            (if self.custom { CUSTOM_H } else { PRESETS_H }) * rem,
            f32::from(view.width),
            f32::from(view.height),
        );
        let rows = self.presets.iter().enumerate().map(|(i, preset)| {
            let at = preset.at;
            div()
                .id(SharedString::from(format!("snooze-{i}")))
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(u(8.0))
                .px(u(14.0))
                .py(u(6.0))
                .text_size(u(13.0))
                .cursor_pointer()
                .hover(move |s| s.bg(p.surface_raised))
                .when(self.active == i, |d| d.bg(p.surface_raised))
                .child(t(preset.label_key))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(OverlayEvent::Done(at))))
        });
        let body: AnyElement = if self.custom {
            div()
                .flex()
                .flex_col()
                .gap(u(8.0))
                .p(u(14.0))
                .child(div().text_size(u(13.0)).font_weight(FontWeight::SEMIBOLD).child(t("snooze.custom")))
                .child(div().text_size(u(12.0)).text_color(p.text2).child(t("snooze.date")))
                .child(text_field(&self.date))
                .child(div().text_size(u(12.0)).text_color(p.text2).child(t("snooze.time")))
                .child(text_field(&self.time))
                .when(self.error, |d| d.child(div().text_size(u(12.0)).text_color(p.danger).child(t("snooze.invalid"))))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(u(6.0))
                        .child(
                            text_button("snooze-back", t("common.cancel"), p.text2, p)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.custom = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            primary_button("snooze-save", t("snooze.confirm"), true, p)
                                .on_click(cx.listener(|this, _, _, cx| this.save_custom(cx))),
                        ),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .child(div().px(u(14.0)).pt(u(6.0)).pb(u(4.0)).text_size(u(12.0)).text_color(p.text2).child(t("snooze.title")))
                .children(rows)
                .child(div().my(u(4.0)).h(px(1.0)).w_full().bg(p.hairline))
                .child(
                    div()
                        .id("snooze-custom")
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(u(8.0))
                        .px(u(14.0))
                        .py(u(6.0))
                        .text_size(u(13.0))
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.surface_raised))
                        .when(self.active == 3, |d| d.bg(p.surface_raised))
                        .child(icon(ic::CLOCK, 16.0).text_color(p.text2))
                        .child(t("snooze.custom"))
                        .on_click(cx.listener(|this, _, window, cx| this.open_custom(window, cx))),
                )
                .into_any_element()
        };
        scrim("snooze-scrim", false)
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Dismiss)))
            .on_mouse_down(MouseButton::Right, cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Dismiss)))
            .child(
                div()
                    .absolute()
                    .left(px(pos.left))
                    .top(px(pos.top))
                    .w(u(W))
                    .py(u(6.0))
                    .rounded(u(12.0))
                    .border_1()
                    .border_color(p.hairline_strong)
                    .bg(p.surface)
                    .text_color(p.text1)
                    .shadow_lg()
                    .occlude()
                    .child(body),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::parse_custom_time;
    use chrono::{Local, TimeZone};

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
        Local.with_ymd_and_hms(y, mo, d, h, mi, 0).unwrap().timestamp_millis()
    }

    #[test]
    fn parses_a_future_local_date_and_time() {
        let now = at(2026, 1, 7, 12, 0);
        assert_eq!(parse_custom_time("2026-01-08", "09:30", now), Some(at(2026, 1, 8, 9, 30)));
        assert_eq!(parse_custom_time(" 2026-01-08 ", " 9:05 ", now), Some(at(2026, 1, 8, 9, 5)));
    }

    #[test]
    fn rejects_past_times_and_garbage() {
        let now = at(2026, 1, 7, 12, 0);
        assert_eq!(parse_custom_time("2026-01-07", "11:59", now), None);
        assert_eq!(parse_custom_time("2026-01-07", "12:00", now), None);
        assert_eq!(parse_custom_time("nope", "09:00", now), None);
        assert_eq!(parse_custom_time("2026-01-08", "25:00", now), None);
    }
}
