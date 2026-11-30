//! The toast chip (bottom-left): a dark message with an optional Undo button. Stays dark in both themes.

use gpui_kit::*;

use crate::app::MailApp;
use crate::i18n::t;
use crate::theme::{Palette, u};

impl MailApp {
    pub(crate) fn render_toast(&mut self, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let toast = self.toast.as_ref()?;
        let has_undo = toast.undo.is_some();
        let message = toast.message.clone();
        Some(
            div()
                .absolute()
                .bottom(u(24.0))
                .left(u(24.0))
                .max_w(u(520.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(u(16.0))
                .px(u(20.0))
                .py(u(14.0))
                .rounded(u(8.0))
                .bg(p.toast_bg)
                .when_dark_border(p)
                .text_size(u(14.0))
                .text_color(rgb(0xe8eaed))
                .shadow_lg()
                .occlude()
                .child(div().min_w_0().child(message))
                .when(has_undo, |d| {
                    d.child(
                        div()
                            .id("toast-undo")
                            .flex_none()
                            .cursor_pointer()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(0x8ab4f8))
                            .hover(|s| s.text_decoration_1())
                            .child(t("toast.undo"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.run_undo(cx);
                            })),
                    )
                })
                .into_any_element(),
        )
    }
}

trait WhenDarkBorder: Styled + Sized {
    /// On dark surfaces a hairline keeps the toast from bleeding into the background.
    fn when_dark_border(self, p: Palette) -> Self {
        if p.dark { self.border_1().border_color(p.hairline_strong) } else { self }
    }
}

impl<T: Styled + Sized> WhenDarkBorder for T {}

use gpui_kit::prelude::FluentBuilder as _;
