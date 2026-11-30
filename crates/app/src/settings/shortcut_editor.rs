//! The "Customize shortcuts" modal (port of `ShortcutSettingsModal.tsx`): rebind or disable the
//! shortcuts of the active scheme. Records a single chord or a two-key sequence from the keyboard,
//! rejects reserved/invalid keys (`validate_chord`), refuses keys that would shadow a sequence prefix
//! and asks before taking a key that another action uses (`find_conflicts`); the resulting per-scheme
//! overrides are persisted through `MailApp::update_settings`.
//!
//! The Electron modal used `alert`/`confirm` for the last two cases; here they are inline notices.
//! While recording, keystrokes are captured by the recorder element (Escape cancels the recording,
//! otherwise it closes the modal).

use gn_core::settings::ShortcutScheme;
use gn_core::shortcut_engine::{
    ChordEvent, ShortcutPlatform, action_desc_key, apply_overrides, bindings_for_scheme, chord_from_event, editable_shortcut_rows, find_conflicts, has_prefix_collision,
    validate_chord,
};
use gn_core::shortcuts::{KeyChord, SchemeOverrides, ShortcutAction, ShortcutKeys, ShortcutOverride};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::MailApp;
use crate::i18n::{t, t_args, translate};
use crate::icon_data as ic;
use crate::theme::{Palette, pal, u};
use crate::views::widgets::icon;

/// Tells the host to remove the modal.
pub struct CloseShortcutEditor;

impl EventEmitter<CloseShortcutEditor> for ShortcutEditor {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Single,
    Sequence,
}

/// A recorded key that collides with other actions, waiting for the user's confirmation.
struct PendingConflict {
    action: ShortcutAction,
    keys: ShortcutKeys,
    conflicts: Vec<ShortcutAction>,
}

pub struct ShortcutEditor {
    app: Entity<MailApp>,
    focus: FocusHandle,
    recorder: FocusHandle,
    recording: Option<ShortcutAction>,
    mode: Mode,
    first: Option<KeyChord>,
    /// i18n key (or full message) explaining why the last key press was rejected.
    notice: Option<String>,
    pending: Option<PendingConflict>,
    _observe: Subscription,
}

/// Maps a gpui keystroke to the browser-style `KeyboardEvent.key` the shortcut engine matches on.
fn browser_key(ks: &Keystroke, ctrl_or_meta: bool) -> String {
    let named = match ks.key.as_str() {
        "escape" => Some("Escape"),
        "up" => Some("ArrowUp"),
        "down" => Some("ArrowDown"),
        "left" => Some("ArrowLeft"),
        "right" => Some("ArrowRight"),
        "enter" => Some("Enter"),
        "tab" => Some("Tab"),
        "space" => Some(" "),
        "backspace" => Some("Backspace"),
        "delete" => Some("Delete"),
        "home" => Some("Home"),
        "end" => Some("End"),
        "pageup" => Some("PageUp"),
        "pagedown" => Some("PageDown"),
        "shift" => Some("Shift"),
        "control" => Some("Control"),
        "alt" => Some("Alt"),
        "platform" => Some("Meta"),
        _ => None,
    };
    if let Some(n) = named {
        return n.to_string();
    }
    // The produced character already carries Shift (`#`, `A`); with Ctrl held gpui reports none.
    if !ctrl_or_meta
        && let Some(c) = ks.key_char.as_deref().filter(|c| !c.is_empty() && !c.chars().all(char::is_control))
    {
        return c.to_string();
    }
    if ks.modifiers.shift && ks.key.chars().count() == 1 { ks.key.to_uppercase() } else { ks.key.clone() }
}

impl ShortcutEditor {
    pub fn new(app: Entity<MailApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&app, |_, _, cx| cx.notify());
        let this = Self {
            app,
            focus: cx.focus_handle(),
            recorder: cx.focus_handle(),
            recording: None,
            mode: Mode::Single,
            first: None,
            notice: None,
            pending: None,
            _observe,
        };
        window.focus(&this.focus, cx);
        // The app-level shortcut router stands down while keys are being recorded.
        crate::interactions::shortcuts::set_overlay_open(true);
        this
    }

    fn scheme(&self, cx: &App) -> ShortcutScheme {
        self.app.read(cx).settings().shortcut_scheme
    }

    fn overrides(&self, cx: &App) -> SchemeOverrides {
        let s = self.app.read(cx).settings();
        match s.shortcut_scheme {
            ShortcutScheme::Gmail => s.shortcut_overrides.gmail.clone(),
            ShortcutScheme::Outlook => s.shortcut_overrides.outlook.clone(),
        }
    }

    fn save(&mut self, next: SchemeOverrides, cx: &mut Context<Self>) {
        let scheme = self.scheme(cx);
        self.app.update(cx, |app, cx| {
            app.update_settings(
                move |s| match scheme {
                    ShortcutScheme::Gmail => s.shortcut_overrides.gmail = next,
                    ShortcutScheme::Outlook => s.shortcut_overrides.outlook = next,
                },
                cx,
            )
        });
    }

    fn cancel_recording(&mut self, cx: &mut Context<Self>) {
        self.recording = None;
        self.first = None;
        self.notice = None;
        cx.notify();
    }

    fn start_recording(&mut self, action: ShortcutAction, window: &mut Window, cx: &mut Context<Self>) {
        self.recording = Some(action);
        self.mode = Mode::Single;
        self.first = None;
        self.notice = None;
        self.pending = None;
        window.focus(&self.recorder, cx);
        cx.notify();
    }

    fn apply(&mut self, action: ShortcutAction, keys: ShortcutKeys, conflicts: &[ShortcutAction], cx: &mut Context<Self>) {
        let mut next = self.overrides(cx);
        next.insert(action, ShortcutOverride { keys: Some(keys) });
        for c in conflicts {
            next.insert(*c, ShortcutOverride { keys: None });
        }
        self.save(next, cx);
        self.pending = None;
        self.cancel_recording(cx);
    }

    fn commit(&mut self, action: ShortcutAction, keys: ShortcutKeys, cx: &mut Context<Self>) {
        let scheme = self.scheme(cx);
        let effective = apply_overrides(bindings_for_scheme(scheme), &self.overrides(cx));
        if has_prefix_collision(&effective, &keys, action) {
            self.notice = Some(t("shortcutEditor.prefixCollision"));
            self.first = None;
            cx.notify();
            return;
        }
        let conflicts = find_conflicts(&effective, &keys, action);
        if conflicts.is_empty() {
            self.apply(action, keys, &[], cx);
        } else {
            self.pending = Some(PendingConflict { action, keys, conflicts });
            self.recording = None;
            self.first = None;
            self.notice = None;
            cx.notify();
        }
    }

    fn on_record_key(&mut self, ks: &Keystroke, cx: &mut Context<Self>) {
        let Some(action) = self.recording else { return };
        let scheme = self.scheme(cx);
        let ctrl_or_meta = ks.modifiers.control || ks.modifiers.platform;
        let key = browser_key(ks, ctrl_or_meta);
        // Lone modifier presses are ignored while waiting.
        if matches!(key.as_str(), "Control" | "Meta" | "Alt" | "Shift") {
            return;
        }
        let ev = ChordEvent { key: &key, shift_key: ks.modifiers.shift, ctrl_key: ks.modifiers.control, meta_key: ks.modifiers.platform, alt_key: ks.modifiers.alt };
        if let Err(reason) = validate_chord(&ev, scheme, ShortcutPlatform::current()) {
            self.notice = Some(t(reason));
            cx.notify();
            return;
        }
        self.notice = None;
        let chord = chord_from_event(&ev);
        match (self.mode, self.first.take()) {
            (Mode::Single, _) => self.commit(action, ShortcutKeys::Single(chord), cx),
            (Mode::Sequence, None) => {
                self.first = Some(chord);
                cx.notify();
            }
            (Mode::Sequence, Some(first)) => self.commit(action, ShortcutKeys::Sequence([first, chord]), cx),
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        cx.emit(CloseShortcutEditor);
    }
}

impl Drop for ShortcutEditor {
    fn drop(&mut self) {
        crate::interactions::shortcuts::set_overlay_open(false);
    }
}

fn link_button(id: SharedString, label: String, color: Hsla, p: Palette) -> Stateful<Div> {
    div().id(id).flex_none().cursor_pointer().text_size(u(12.0)).text_color(color).hover(move |s| s.bg(p.hover)).px(u(4.0)).rounded(u(4.0)).child(label)
}

impl Render for ShortcutEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let scheme = self.scheme(cx);
        let overrides = self.overrides(cx);
        let groups = editable_shortcut_rows(scheme, &overrides, ShortcutPlatform::current(), &translate);

        let rows: Vec<Div> = groups.into_iter().map(|g| {
            let rows = g.rows.into_iter().map(|row| {
                let action = row.action;
                let key = format!("{action:?}");
                let recording = self.recording == Some(action);
                let controls: AnyElement = if recording {
                    let prompt = match (&self.notice, self.mode, &self.first) {
                        (Some(n), _, _) => n.clone(),
                        (None, Mode::Sequence, None) => t("shortcutEditor.capture.first"),
                        (None, Mode::Sequence, Some(_)) => t("shortcutEditor.capture.second"),
                        (None, Mode::Single, _) => t("shortcutEditor.recording"),
                    };
                    let mode_btn = |id: &'static str, label: String, active: bool, mode: Mode, cx: &mut Context<Self>| {
                        div()
                            .id(id)
                            .cursor_pointer()
                            .when(active, |d| d.font_weight(FontWeight::BOLD))
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.mode = mode;
                                this.first = None;
                                cx.notify();
                            }))
                    };
                    div()
                        .id(SharedString::from(format!("recorder-{key}")))
                        .track_focus(&self.recorder)
                        .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                            cx.stop_propagation();
                            if ev.keystroke.key == "escape" {
                                this.cancel_recording(cx);
                            } else {
                                this.on_record_key(&ev.keystroke, cx);
                            }
                        }))
                        .flex()
                        .flex_col()
                        .gap(u(4.0))
                        .px(u(8.0))
                        .py(u(6.0))
                        .rounded(u(6.0))
                        .text_size(u(12.0))
                        .bg(p.hover)
                        .border_1()
                        .border_color(p.accent)
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(u(4.0))
                                .child(mode_btn("mode-single", t("shortcutEditor.mode.single"), self.mode == Mode::Single, Mode::Single, cx))
                                .child("·")
                                .child(mode_btn("mode-seq", t("shortcutEditor.mode.sequence"), self.mode == Mode::Sequence, Mode::Sequence, cx)),
                        )
                        .child(div().text_color(if self.notice.is_some() { p.danger } else { p.text1 }).child(prompt))
                        .child(
                            div()
                                .id("recorder-cancel")
                                .cursor_pointer()
                                .text_color(p.text2)
                                .child(t("shortcutEditor.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| this.cancel_recording(cx))),
                        )
                        .into_any_element()
                } else {
                    let disabled = row.disabled;
                    let overridden = row.overridden;
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(u(8.0))
                        .child(
                            div()
                                .px(u(8.0))
                                .py(u(2.0))
                                .rounded(u(6.0))
                                .bg(p.hover)
                                .text_size(u(12.0))
                                .text_color(p.text2)
                                .child(if disabled { t("shortcutEditor.disabled") } else { row.keys.clone() }),
                        )
                        .child(link_button(SharedString::from(format!("rec-{key}")), t("shortcutEditor.record"), p.accent, p).on_click(cx.listener(move |this, _, window, cx| this.start_recording(action, window, cx))))
                        .when(!disabled, |d| {
                            d.child(link_button(SharedString::from(format!("off-{key}")), t("shortcutEditor.disable"), p.text2, p).on_click(cx.listener(move |this, _, _, cx| {
                                let mut next = this.overrides(cx);
                                next.insert(action, ShortcutOverride { keys: None });
                                this.save(next, cx);
                            })))
                        })
                        .when(overridden, |d| {
                            d.child(link_button(SharedString::from(format!("reset-{key}")), t("shortcutEditor.reset"), p.text2, p).on_click(cx.listener(move |this, _, _, cx| {
                                let mut next = this.overrides(cx);
                                next.remove(&action);
                                this.save(next, cx);
                            })))
                        })
                        .into_any_element()
                };
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(u(8.0))
                    .py(u(6.0))
                    .border_t_1()
                    .border_color(p.hairline)
                    .child(div().text_size(u(13.0)).child(t(row.desc_key)))
                    .child(controls)
            });
            div()
                .mb(u(16.0))
                .child(div().mb(u(6.0)).text_size(u(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.text2).child(t(g.label_key).to_uppercase()))
                .children(rows)
        }).collect();

        let conflict_bar = self.pending.as_ref().map(|pc| {
            let names = pc.conflicts.iter().map(|a| t(action_desc_key(*a))).collect::<Vec<_>>().join(", ");
            let (action, keys, conflicts) = (pc.action, pc.keys.clone(), pc.conflicts.clone());
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(u(10.0))
                .mb(u(12.0))
                .px(u(12.0))
                .py(u(8.0))
                .rounded(u(8.0))
                .bg(p.hover)
                .text_size(u(13.0))
                .child(div().flex_1().child(t_args("shortcutEditor.conflict", &[("actions", &names)])))
                .child(link_button("conflict-cancel".into(), t("common.cancel"), p.text2, p).on_click(cx.listener(|this, _, _, cx| {
                    this.pending = None;
                    cx.notify();
                })))
                .child(link_button("conflict-ok".into(), t("dialog.ok"), p.accent, p).on_click(cx.listener(move |this, _, _, cx| {
                    this.apply(action, keys.clone(), &conflicts, cx);
                })))
        });

        div()
            .id("shortcut-editor")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    cx.stop_propagation();
                    if this.recording.is_some() {
                        this.cancel_recording(cx);
                    } else {
                        this.close(cx);
                    }
                }
            }))
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(hsla(0.0, 0.0, 0.0, 0.4))
            .occlude()
            .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
            .child(
                div()
                    .id("shortcut-editor-card")
                    .w(u(560.0))
                    .max_w(relative(0.95))
                    .max_h(relative(0.8))
                    .flex()
                    .flex_col()
                    .rounded(u(16.0))
                    .bg(p.surface_raised)
                    .text_color(p.text1)
                    .shadow_lg()
                    .occlude()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .px(u(24.0))
                            .pt(u(24.0))
                            .pb(u(12.0))
                            .child(div().text_size(u(16.0)).font_weight(FontWeight::SEMIBOLD).child(t("shortcutEditor.title")))
                            .child(
                                div()
                                    .id("shortcut-editor-close")
                                    .p(u(6.0))
                                    .rounded_full()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.hover))
                                    .child(icon(ic::CLOSE, 16.0).text_color(p.text2))
                                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                            ),
                    )
                    .child(
                        div()
                            .id("shortcut-editor-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(u(24.0))
                            .pb(u(24.0))
                            .children(conflict_bar)
                            .children(rows)
                            .child(
                                div().flex().justify_end().mt(u(16.0)).child(
                                    link_button("reset-all".into(), t("shortcutEditor.resetAll"), p.text2, p).on_click(cx.listener(|this, _, _, cx| {
                                        this.save(SchemeOverrides::new(), cx);
                                    })),
                                ),
                            ),
                    ),
            )
    }
}
