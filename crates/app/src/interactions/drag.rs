//! Drag payloads for the cross-account copy gesture: a thread row or a sidebar label dragged onto an
//! account card of the drop bar. The shell's thread list and sidebar start the drags with these types.

use gpui_kit::*;

use crate::theme::{pal, u};

/// A thread dragged from the list (the drag source is always the active account).
#[derive(Clone, Debug)]
pub struct ThreadDrag {
    pub account_id: i64,
    pub thread_id: String,
    pub subject: String,
}

/// A user label dragged from the sidebar.
#[derive(Clone, Debug)]
pub struct LabelDrag {
    pub account_id: i64,
    pub label_id: String,
    pub label_name: String,
}

/// Set while one of our drags is running, so the drop bar knows to show.
pub(crate) struct ActiveDragKind;

impl Global for ActiveDragKind {}

/// The floating chip that follows the cursor while dragging.
pub struct DragChip {
    text: SharedString,
}

impl DragChip {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into() }
    }
}

impl Render for DragChip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        div()
            .max_w(u(280.0))
            .truncate()
            .px(u(12.0))
            .py(u(6.0))
            .rounded(u(8.0))
            .bg(p.surface)
            .border_1()
            .border_color(p.accent)
            .text_size(u(13.0))
            .text_color(p.text1)
            .shadow_lg()
            .child(self.text.clone())
    }
}

impl ThreadDrag {
    /// Drag constructor for `on_drag`: records the kind and builds the cursor chip.
    pub fn start(&self, _offset: Point<Pixels>, _window: &mut Window, cx: &mut App) -> Entity<DragChip> {
        cx.set_global(ActiveDragKind);
        let text = if self.subject.is_empty() { crate::i18n::t("common.noSubject") } else { self.subject.clone() };
        cx.new(|_| DragChip::new(text))
    }
}

impl LabelDrag {
    pub fn start(&self, _offset: Point<Pixels>, _window: &mut Window, cx: &mut App) -> Entity<DragChip> {
        cx.set_global(ActiveDragKind);
        cx.new(|_| DragChip::new(self.label_name.clone()))
    }
}
