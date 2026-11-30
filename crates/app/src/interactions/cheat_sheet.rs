//! The keyboard-shortcut cheat sheet (`ShortcutCheatSheet.tsx`): every binding of the active scheme,
//! with the user's overrides applied, grouped by category and generated from the same tables the
//! router uses so it never drifts.

use gn_core::settings::ShortcutScheme;
use gn_core::shortcut_engine::{CheatSheetGroup, ShortcutPlatform, apply_overrides, bindings_for_scheme, cheat_sheet_groups};
use gn_core::shortcuts::SchemeOverrides;
use gpui_kit::*;

use super::overlay::{Overlay, OverlayEvent};
use super::ui::{centered, modal_card, scrim};
use crate::i18n::{t, translate};
use crate::icon_data as ic;
use crate::theme::{pal, u};
use crate::views::widgets::icon_button;

pub struct CheatSheet {
    groups: Vec<CheatSheetGroup>,
}

impl CheatSheet {
    pub fn new(scheme: ShortcutScheme, overrides: &SchemeOverrides, platform: ShortcutPlatform) -> Self {
        let bindings = apply_overrides(bindings_for_scheme(scheme), overrides);
        Self { groups: cheat_sheet_groups(&bindings, platform, &translate) }
    }
}

impl EventEmitter<OverlayEvent<()>> for CheatSheet {}

impl Overlay for CheatSheet {
    fn on_key(&mut self, ks: &Keystroke, _: &mut Window, cx: &mut Context<Self>) -> bool {
        if ks.key == "escape" {
            cx.emit(OverlayEvent::Dismiss);
        }
        // The sheet owns the keyboard while open (it is a modal), so nothing leaks to the list.
        true
    }
}

impl Render for CheatSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let groups = self.groups.iter().map(|g| {
            div()
                .mb(u(16.0))
                .child(
                    div()
                        .mb(u(6.0))
                        .text_size(u(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text2)
                        .child(t(g.label_key).to_uppercase()),
                )
                .children(g.rows.iter().map(|row| {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .py(u(6.0))
                        .border_t_1()
                        .border_color(p.hairline)
                        .child(div().text_size(u(13.0)).child(t(row.desc_key)))
                        .child(
                            div()
                                .flex_none()
                                .px(u(8.0))
                                .py(u(2.0))
                                .rounded(u(6.0))
                                .bg(p.hover)
                                .text_size(u(12.0))
                                .text_color(p.text2)
                                .child(row.keys.clone()),
                        )
                }))
        });
        scrim("sheet-scrim", true)
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Dismiss)))
            .child(centered(
                modal_card(p, 560.0)
                    .p(u(24.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .mb(u(16.0))
                            .child(div().text_size(u(16.0)).font_weight(FontWeight::SEMIBOLD).child(t("shortcuts.sheet.title")))
                            .child(
                                icon_button("sheet-close", ic::CLOSE, 32.0, 16.0, p.text2, p)
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(OverlayEvent::Dismiss))),
                            ),
                    )
                    .child(div().id("sheet-scroll").min_h_0().overflow_y_scroll().children(groups)),
            ))
    }
}
