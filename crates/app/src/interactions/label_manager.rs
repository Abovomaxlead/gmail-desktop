//! User-label management (`LabelManager.tsx` + `LabelColorPicker.tsx`): a create form (name + colour
//! swatch) and the list of user labels with recolour / rename / delete controls. [`LabelManagerBody`]
//! is the embeddable view (the Settings Labels tab hosts it); [`LabelManagerModal`] wraps it in the
//! dialog opened by the sidebar's manage-labels button.

use gn_core::label_color_names::label_color_name;
use gn_core::label_colors::GMAIL_LABEL_COLORS;
use gn_core::{LabelRow, LabelType};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::label_ops;
use super::overlay::{Overlay, OverlayEvent};
use super::ui::{centered, modal_card, scrim, text_button, text_field};
use crate::app::MailApp;
use crate::i18n::{t, t_args, translate};
use crate::icon_data as ic;
use crate::logic::hex_u32;
use crate::theme::{Palette, pal, u};
use crate::views::widgets::{icon, icon_button, tooltip};

#[derive(Clone, PartialEq, Eq)]
enum Picker {
    New,
    Label(String),
}

pub struct LabelManagerBody {
    app: WeakEntity<MailApp>,
    name: Entity<InputState>,
    color: Option<(String, String)>,
    picker: Option<Picker>,
    editing: Option<(String, Entity<InputState>)>,
    deleting: Option<String>,
    _subs: Vec<Subscription>,
}

impl LabelManagerBody {
    pub fn new(app: Entity<MailApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(t("labels.newPlaceholder")));
        let sub = cx.subscribe_in(&name, window, |this: &mut Self, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { .. } => this.create(window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        // Re-render when labels reload underneath us.
        let observe = cx.observe(&app, |_, _, cx| cx.notify());
        Self { app: app.downgrade(), name, color: None, picker: None, editing: None, deleting: None, _subs: vec![sub, observe] }
    }

    fn user_labels(&self, cx: &App) -> Vec<LabelRow> {
        self.app
            .read_with(cx, |a, _| a.labels().iter().filter(|l| l.kind == LabelType::User).cloned().collect())
            .unwrap_or_default()
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        let color = self.color.take();
        label_ops::create(&self.app, cx, name, color);
        self.picker = None;
        self.name.update(cx, |s, cx| s.set_value("", window, cx));
        cx.notify();
    }

    fn start_rename(&mut self, label: &LabelRow, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |s, cx| s.set_value(label.name.as_str(), window, cx));
        let handle = input.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        let id = label.id.clone();
        let label = label.clone();
        let sub = cx.subscribe(&input, move |this: &mut Self, input, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                let n = input.read(cx).value().trim().to_string();
                if !n.is_empty() {
                    this.rename(&label, &n, cx);
                }
                this.editing = None;
                cx.notify();
            }
        });
        self._subs.push(sub);
        self.editing = Some((id, input));
        cx.notify();
    }

    fn rename(&mut self, label: &LabelRow, name: &str, cx: &mut Context<Self>) {
        label_ops::rename(&self.app, cx, label, name);
    }

    fn set_color(&mut self, label: &LabelRow, color: Option<(String, String)>, cx: &mut Context<Self>) {
        label_ops::set_color(&self.app, cx, label, color);
    }

    fn delete(&mut self, id: String, cx: &mut Context<Self>) {
        label_ops::delete(&self.app, cx, id);
        self.deleting = None;
        cx.notify();
    }

    /// Escape inside the body: cancels an inline edit/confirm/picker first. Returns whether it did.
    pub fn cancel_inline(&mut self, cx: &mut Context<Self>) -> bool {
        let had = self.editing.is_some() || self.deleting.is_some() || self.picker.is_some();
        self.editing = None;
        self.deleting = None;
        self.picker = None;
        if had {
            cx.notify();
        }
        had
    }

    fn palette_grid(&self, current: Option<String>, p: Palette, cx: &mut Context<Self>, target: Picker) -> impl IntoElement {
        let swatches = GMAIL_LABEL_COLORS.iter().enumerate().map(|(i, c)| {
            let selected = current.as_deref() == Some(c.bg);
            let tg = target.clone();
            div()
                .id(SharedString::from(format!("swatch-{i}")))
                .size(u(24.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(4.0))
                .cursor_pointer()
                .bg(hex_u32(c.bg).map_or(p.hairline_strong, |v| rgb(v).into()))
                .border_1()
                .border_color(if selected { p.text1 } else { p.hairline_strong })
                .when(selected, |d| d.border_2())
                .tooltip(tooltip(label_color_name(c.bg).resolve(&translate)))
                .when(selected, |d| d.child(icon(ic::CHECK, 12.0).text_color(hex_u32(c.text).map_or(p.text1, |v| rgb(v).into()))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let color = Some((c.bg.to_string(), c.text.to_string()));
                    match &tg {
                        Picker::New => this.color = color,
                        Picker::Label(id) => {
                            if let Some(l) = this.user_labels(cx).into_iter().find(|l| &l.id == id) {
                                this.set_color(&l, color, cx);
                            }
                        }
                    }
                    this.picker = None;
                    cx.notify();
                }))
        });
        let tg = target.clone();
        div()
            .flex()
            .flex_col()
            .gap(u(6.0))
            .p(u(8.0))
            .my(u(4.0))
            .w(u(140.0))
            .rounded(u(8.0))
            .border_1()
            .border_color(p.hairline_strong)
            .bg(p.surface)
            .child(div().flex().flex_row().flex_wrap().gap(u(4.0)).children(swatches))
            .child(
                text_button("swatch-none", t("labels.none"), p.text1, p).on_click(cx.listener(move |this, _, _, cx| {
                    match &tg {
                        Picker::New => this.color = None,
                        Picker::Label(id) => {
                            if let Some(l) = this.user_labels(cx).into_iter().find(|l| &l.id == id) {
                                this.set_color(&l, None, cx);
                            }
                        }
                    }
                    this.picker = None;
                    cx.notify();
                })),
            )
    }

    fn swatch_button(&self, id: SharedString, color: Option<&str>, p: Palette) -> Stateful<Div> {
        div()
            .id(id)
            .size(u(20.0))
            .flex_none()
            .rounded(u(4.0))
            .border_1()
            .border_color(p.hairline_strong)
            .cursor_pointer()
            .when_some(color.and_then(hex_u32), |d, c| d.bg(rgb(c)))
            .tooltip(tooltip(t("labels.setColor")))
    }
}

impl Render for LabelManagerBody {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let labels = self.user_labels(cx);
        let can_create = !self.name.read(cx).value().trim().is_empty();
        let new_color = self.color.as_ref().map(|c| c.0.clone());
        let create_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(u(6.0))
            .mb(u(12.0))
            .child(div().flex_1().child(text_field(&self.name)))
            .child(
                self.swatch_button(SharedString::from("new-swatch"), new_color.as_deref(), p).on_click(cx.listener(|this, _, _, cx| {
                    this.picker = if this.picker == Some(Picker::New) { None } else { Some(Picker::New) };
                    cx.notify();
                })),
            )
            .child(
                text_button("label-create", t("labels.create"), if can_create { p.accent } else { p.text3 }, p)
                    .when(!can_create, |d| d.opacity(0.5))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.create(window, cx);
                    })),
            );
        let mut rows: Vec<Div> = Vec::new();
        for l in labels {
          rows.push({
            let editing = self.editing.as_ref().filter(|(id, _)| *id == l.id).map(|(_, i)| i.clone());
            let confirming = self.deleting.as_deref() == Some(l.id.as_str());
            let picker_open = self.picker == Some(Picker::Label(l.id.clone()));
            let (id_pick, id_edit, id_del) = (l.id.clone(), l.clone(), l.id.clone());
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(u(6.0))
                        .py(u(4.0))
                        .child(div().size(u(12.0)).flex_none().rounded_full().bg(l.color.as_deref().and_then(hex_u32).map_or(p.text3, |c| rgb(c).into())))
                        .child(match editing {
                            Some(input) => div().flex_1().child(text_field(&input)).into_any_element(),
                            None => div().flex_1().min_w_0().truncate().text_size(u(14.0)).child(l.name.clone()).into_any_element(),
                        })
                        .child(
                            self.swatch_button(SharedString::from(format!("swatch-{}", l.id)), l.color.as_deref(), p)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let want = Picker::Label(id_pick.clone());
                                    this.picker = if this.picker.as_ref() == Some(&want) { None } else { Some(want) };
                                    cx.notify();
                                })),
                        )
                        .child(
                            text_button(SharedString::from(format!("rename-{}", l.id)), t("labels.rename"), p.text1, p).on_click(
                                cx.listener(move |this, _, window, cx| this.start_rename(&id_edit, window, cx)),
                            ),
                        )
                        .child(
                            text_button(SharedString::from(format!("delete-{}", l.id)), t("labels.delete"), p.text1, p).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.deleting = Some(id_del.clone());
                                    cx.notify();
                                }),
                            ),
                        ),
                )
                .when(picker_open, |d| d.child(self.palette_grid(l.color.clone(), p, cx, Picker::Label(l.id.clone()))))
                .when(confirming, |d| {
                    let id = l.id.clone();
                    d.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(u(8.0))
                            .pb(u(6.0))
                            .pl(u(18.0))
                            .text_size(u(13.0))
                            .text_color(p.danger)
                            .child(div().flex_1().child(t_args("labels.deleteConfirm", &[("name", &l.name)])))
                            .child(text_button("del-cancel", t("common.cancel"), p.text2, p).on_click(cx.listener(|this, _, _, cx| {
                                this.deleting = None;
                                cx.notify();
                            })))
                            .child(
                                text_button("del-confirm", t("labels.delete"), p.danger, p)
                                    .on_click(cx.listener(move |this, _, _, cx| this.delete(id.clone(), cx))),
                            ),
                    )
                })
          });
        }
        div()
            .flex()
            .flex_col()
            .child(create_row)
            .when(self.picker == Some(Picker::New), |d| d.child(self.palette_grid(new_color, p, cx, Picker::New)))
            .children(rows)
    }
}

/// The dialog wrapper around [`LabelManagerBody`].
pub struct LabelManagerModal {
    body: Entity<LabelManagerBody>,
}

impl LabelManagerModal {
    pub fn new(app: Entity<MailApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self { body: cx.new(|cx| LabelManagerBody::new(app, window, cx)) }
    }
}

impl EventEmitter<OverlayEvent<()>> for LabelManagerModal {}

impl Overlay for LabelManagerModal {
    fn on_key(&mut self, ks: &Keystroke, _: &mut Window, cx: &mut Context<Self>) -> bool {
        if ks.key == "escape" {
            if !self.body.update(cx, |b, cx| b.cancel_inline(cx)) {
                cx.emit(OverlayEvent::Dismiss);
            }
            return true;
        }
        false
    }
}

impl Render for LabelManagerModal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        scrim("labels-scrim", true)
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Dismiss)))
            .child(centered(
                modal_card(p, 420.0)
                    .bg(p.surface)
                    .p(u(16.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .mb(u(12.0))
                            .child(div().font_weight(FontWeight::BOLD).child(t("labels.manage")))
                            .child(
                                icon_button("labels-close", ic::CLOSE, 32.0, 16.0, p.text2, p)
                                    .tooltip(tooltip(t("common.close")))
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Dismiss))),
                            ),
                    )
                    .child(div().id("labels-scroll").min_h_0().overflow_y_scroll().child(self.body.clone())),
            ))
    }
}
