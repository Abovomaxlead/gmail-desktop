//! Schematic preview thumbnails of the Appearance tab (port of the preview half of
//! `settings/LayoutControls.tsx`): each layout choice carries a tiny drawing of what it does. The radio
//! group and segmented control themselves live in `primitives`.

use gn_core::settings::{AttachmentsPosition, Density, InboxType, PaneLayout, PanelWidth, ReaderWidth};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::{Palette, u};

fn thumb(p: Palette) -> Div {
    div().w(u(74.0)).h(u(50.0)).flex_none().flex().flex_row().gap(u(3.0)).p(u(4.0)).overflow_hidden().rounded(u(6.0)).border_1().border_color(p.hairline_strong).bg(p.surface_raised)
}

fn panel(p: Palette) -> Div {
    div().flex().flex_col().gap(u(3.0)).p(u(3.0)).rounded(u(3.0)).bg(p.surface)
}

/// A grey text-line stand-in at `frac` of the panel width.
fn bar(p: Palette, frac: f32) -> Div {
    div().h(u(4.0)).w(relative(frac)).flex_none().rounded(u(2.0)).bg(p.text2.opacity(0.45))
}

fn accent_block(p: Palette) -> Div {
    div().flex_none().rounded(u(3.0)).bg(p.accent.opacity(0.55))
}

pub fn pane_preview(layout: PaneLayout, p: Palette) -> Div {
    match layout {
        PaneLayout::Bottom => thumb(p)
            .flex_col()
            .child(panel(p).flex_none().h(u(18.0)).child(bar(p, 1.0)).child(bar(p, 0.8)))
            .child(panel(p).flex_1().child(bar(p, 0.6)).child(bar(p, 1.0))),
        PaneLayout::Off => thumb(p).child(panel(p).flex_1().child(bar(p, 1.0)).child(bar(p, 0.9)).child(bar(p, 1.0)).child(bar(p, 0.75))),
        PaneLayout::Right => thumb(p)
            .child(panel(p).flex_none().w(u(24.0)).child(bar(p, 1.0)).child(bar(p, 1.0)).child(bar(p, 0.8)))
            .child(panel(p).flex_1().child(bar(p, 0.7)).child(bar(p, 1.0)).child(bar(p, 0.85))),
    }
}

pub fn list_width_preview(width: PanelWidth, p: Palette) -> Div {
    let w = match width {
        PanelWidth::Narrow => 16.0,
        PanelWidth::Wide => 36.0,
        PanelWidth::Normal => 26.0,
    };
    thumb(p)
        .child(panel(p).flex_none().w(u(w)).child(bar(p, 1.0)).child(bar(p, 0.8)))
        .child(panel(p).flex_1().child(bar(p, 0.7)).child(bar(p, 1.0)))
}

pub fn sidebar_width_preview(width: PanelWidth, p: Palette) -> Div {
    let w = match width {
        PanelWidth::Narrow => 10.0,
        PanelWidth::Wide => 24.0,
        PanelWidth::Normal => 16.0,
    };
    thumb(p).child(accent_block(p).w(u(w))).child(panel(p).flex_1().child(bar(p, 0.7)).child(bar(p, 1.0)))
}

pub fn reader_width_preview(mode: ReaderWidth, p: Palette) -> Div {
    let comfortable = mode == ReaderWidth::Comfortable;
    let (a, b) = if comfortable { (0.55, 0.45) } else { (1.0, 0.85) };
    thumb(p).child(panel(p).flex_1().when(comfortable, |d| d.items_center()).child(bar(p, a)).child(bar(p, a)).child(bar(p, b)))
}

/// Attachment chips (accent blocks) leading or trailing the message body.
pub fn attachments_preview(position: AttachmentsPosition, p: Palette) -> Div {
    let chips = div().flex().flex_row().gap(u(3.0)).flex_none().child(accent_block(p).w(u(15.0)).h(u(7.0))).child(accent_block(p).w(u(11.0)).h(u(7.0)));
    let body = |d: Div| d.child(bar(p, 1.0)).child(bar(p, 0.85)).child(bar(p, 0.7));
    let inner = panel(p).flex_1();
    thumb(p).child(match position {
        AttachmentsPosition::Top => body(inner.child(chips)),
        AttachmentsPosition::Bottom => body(inner).child(chips),
    })
}

pub fn inbox_type_preview(kind: InboxType, p: Palette) -> Div {
    let marker = match kind {
        InboxType::Unread => Some("✉"),
        InboxType::Starred => Some("★"),
        InboxType::Important => Some("›"),
        InboxType::Default => None,
    };
    thumb(p).child(
        panel(p)
            .flex_1()
            .child(
                div().flex().flex_row().items_center().gap(u(3.0)).child(bar(p, 0.55)).children(
                    marker.map(|m| div().ml_auto().text_size(u(9.0)).line_height(relative(1.0)).text_color(p.accent.opacity(0.8)).child(m)),
                ),
            )
            .child(bar(p, 1.0))
            .child(bar(p, 0.8)),
    )
}

pub fn density_preview(mode: Density, p: Palette) -> Div {
    let compact = mode == Density::Compact;
    thumb(p).child(
        panel(p)
            .flex_1()
            .justify_center()
            .gap(u(if compact { 2.0 } else { 4.0 }))
            .child(bar(p, 0.8))
            .child(bar(p, 0.65))
            .child(bar(p, 0.75))
            .when(compact, |d| d.child(bar(p, 0.6))),
    )
}
