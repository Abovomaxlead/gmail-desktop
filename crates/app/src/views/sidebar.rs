//! The left mail navigation: Compose button, Gmail's system folders with counts, hidden views, and the
//! user-label tree (nesting by `/`). Port of `Sidebar.tsx`.

use gn_core::label_colors::GMAIL_LABEL_COLORS;
use gn_core::settings::{Density, sidebar_width_px, visible_system_views};
use gn_core::view::View;
use gn_core::LabelRow;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::widgets::{icon, icon_button, tooltip};
use crate::app::{MailApp, MailAppEvent};
use crate::i18n::t;
use crate::icon_data as ic;
use crate::logic::{SYSTEM_VIEWS, folder_count, hex_u32, is_active, label_depth_and_name, sidebar_user_labels, view_for};
use crate::theme::{Palette, u};

impl MailApp {
    /// Width of the sidebar wrapper (0 when collapsed).
    pub(crate) fn sidebar_width(&self) -> f32 {
        if self.settings.sidebar_collapsed { 0.0 } else { sidebar_width_px(self.settings.sidebar_width) }
    }

    pub(crate) fn render_sidebar(&mut self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let compact = self.settings.sidebar_density == Density::Compact;
        let (row_h, gap, radius, label_left) = if compact { (28.0, 12.0, 12.0, 24.0) } else { (32.0, 18.0, 16.0, 24.0) };
        let visible: Vec<&str> = visible_system_views(&SYSTEM_VIEWS.iter().map(|s| s.key).collect::<Vec<_>>(), &self.settings.hidden_system_views);
        let account = self.active;

        let folder_rows: Vec<AnyElement> = SYSTEM_VIEWS
            .iter()
            .filter(|s| visible.contains(&s.key))
            .map(|s| {
                let title = t(s.title_key);
                let target = view_for(s.key, s.label_id, &title);
                let active = is_active(&self.view, &target);
                let count = folder_count(&self.counts, s.key);
                div()
                    .id(SharedString::from(format!("folder-{}", s.key)))
                    .my(px(1.0))
                    .w_full()
                    .h(u(row_h))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(gap))
                    .pl(u(label_left))
                    .pr(u(12.0))
                    .rounded(u(radius))
                    .cursor_pointer()
                    .text_size(u(14.0))
                    .map(|d| {
                        if active {
                            d.bg(p.accent_row).text_color(p.accent).font_weight(FontWeight::BOLD).hover(move |s| s.bg(p.row_selected))
                        } else {
                            d.text_color(p.text1).hover(move |s| s.bg(p.hover))
                        }
                    })
                    .child(div().size(u(20.0)).flex_none().flex().items_center().justify_center().text_color(if active { p.accent } else { p.text2 }).child(icon(s.icon, 20.0).text_color(if active { p.accent } else { p.text2 })))
                    .child(div().flex_1().min_w_0().truncate().child(title))
                    .child(div().text_size(u(12.0)).text_color(if active { p.accent } else { p.text2 }).child(if count > 0 { count.to_string() } else { String::new() }))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_view(target.clone(), cx)))
                    .into_any_element()
            })
            .collect();

        let labels: Vec<LabelRow> = sidebar_user_labels(&self.labels).into_iter().cloned().collect();
        let label_rows: Vec<AnyElement> = labels
            .into_iter()
            .map(|l| {
                let (depth, short) = label_depth_and_name(&l.name);
                let short = short.to_string();
                let target = View::Label { label_id: l.id.clone(), label_name: short.clone() };
                let active = is_active(&self.view, &target);
                let swatch = l.color.as_deref().and_then(hex_u32);
                let text_on_color = l
                    .color
                    .as_deref()
                    .and_then(|c| GMAIL_LABEL_COLORS.iter().find(|g| g.bg == c))
                    .and_then(|g| hex_u32(g.text));
                let (active_bg, active_fg): (Hsla, Hsla) = match (swatch, text_on_color) {
                    (Some(bg), Some(fg)) => (rgb(bg).into(), rgb(fg).into()),
                    _ => (p.accent_row, p.text1),
                };
                let label_for_menu = l.clone();
                div()
                    .id(SharedString::from(format!("label-{}", l.id)))
                    .my(px(1.0))
                    .w_full()
                    .h(u(row_h))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(gap))
                    .pl(u(label_left + depth as f32 * 14.0))
                    .pr(u(12.0))
                    .rounded(u(radius))
                    .cursor_pointer()
                    .text_size(u(14.0))
                    .map(|d| {
                        if active {
                            d.bg(active_bg).text_color(active_fg).font_weight(FontWeight::SEMIBOLD)
                        } else {
                            d.text_color(p.text1).hover(move |s| s.bg(p.hover))
                        }
                    })
                    .child(div().size(u(16.0)).flex_none().rounded(u(4.0)).bg(swatch.map_or(p.hairline_strong, |c| rgb(c).into())))
                    .child(div().flex_1().min_w_0().truncate().child(short))
                    .child(div().text_size(u(12.0)).text_color(p.text2).child(if l.count > 0 { l.count.to_string() } else { String::new() }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            if let Some(account_id) = this.active {
                                cx.emit(MailAppEvent::LabelContextMenu { account_id, label: label_for_menu.clone(), position: ev.position });
                            }
                        }),
                    )
                    .when(self.accounts.len() > 1, |d| {
                        d.on_drag(
                            crate::interactions::drag::LabelDrag { account_id: account.unwrap_or(-1), label_id: l.id.clone(), label_name: l.name.clone() },
                            crate::interactions::drag::LabelDrag::start,
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.select_view(target.clone(), cx)))
                    .into_any_element()
            })
            .collect();

        div()
            .id("sidebar-scroll")
            .size_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .p(u(8.0))
            .child(
                div().px(u(8.0)).pb(u(8.0)).child(
                    div()
                        .id("compose-button")
                        .w_auto()
                        .self_start()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(u(14.0))
                        .rounded(u(16.0))
                        .py(u(16.0))
                        .pl(u(16.0))
                        .pr(u(24.0))
                        .bg(rgb(0xc2e7ff))
                        .text_size(u(14.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(0x001d35))
                        .shadow_sm()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(0xdbeafe)))
                        .child(icon(ic::COMPOSE, 22.0).text_color(rgb(0x001d35)))
                        .child(t("sidebar.compose"))
                        .on_click(cx.listener(|this, _, _, cx| this.compose_new(cx))),
                ),
            )
            .child(div().flex().flex_col().children(folder_rows))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .pt(u(16.0))
                    .pb(u(6.0))
                    .pl(u(24.0))
                    .pr(u(12.0))
                    .text_size(u(14.0))
                    .text_color(p.text1)
                    .child(t("sidebar.labels"))
                    .child(
                        icon_button("manage-labels", ic::PLUS, 24.0, 16.0, p.text2, p)
                            .tooltip(tooltip(t("sidebar.manageLabels")))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                if let Some(account_id) = account {
                                    cx.emit(MailAppEvent::ManageLabels { account_id });
                                }
                            })),
                    ),
            )
            .child(div().flex().flex_col().children(label_rows))
            .into_any_element()
    }
}
