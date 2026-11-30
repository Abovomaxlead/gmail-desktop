//! Rendering of a [`ComposerView`]: the docked window chrome (minimise / full screen / close), the
//! From / To / Cc / Bcc / Subject rows, attachment chips, the Markdown body with the signature and
//! quoted original under it, the formatting row behind the "Aa" button and the bottom action bar with
//! its popovers (send options, link, emoji, more options with labels). Layout and spacing follow the
//! React `Composer.tsx`.

use std::collections::HashMap;
use std::rc::Rc;

use gn_core::address::format_address;
use gn_core::attachment_limits::base64_bytes;
use gn_core::format_size::format_size;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::composer::{ComposerView, Menu};
use super::markdown::LinePrefix;
use super::ui::{fmt_button, menu_item, menu_surface, primary_button, text_button, tool_button};
use crate::html_render::render::{ImageSlot, LinkHandler, RenderEnv, render_document};
use crate::html_render::{Document, parse_html};
use crate::i18n::{self, t};
use crate::icon_data as ic;
use crate::theme::{Palette, pal, u};
use crate::views::widgets::{icon, tooltip};

const EMOJI: [&str; 20] = [
    "😀", "😃", "😄", "😁", "😅", "😂", "🙂", "😉", "😊", "😍", "😎", "🤔", "👍", "👎", "🙏", "🎉", "❤️", "🔥", "✅", "👏",
];

/// Parses an HTML fragment for the read-only signature/quote blocks.
pub fn parse_block(html: &str) -> Document {
    parse_html(html)
}

fn field_row(p: Palette) -> Div {
    div().flex().flex_row().items_center().gap(u(8.0)).py(u(9.0)).border_b_1().border_color(p.hairline)
}

fn field_label(text: String, p: Palette) -> Div {
    div().w(u(32.0)).flex_none().text_size(u(13.0)).text_color(p.text2).child(text)
}

impl ComposerView {
    fn header(&self, title: String, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let minimized = self.minimized;
        let maximized = self.maximized;
        let inline = self.inline;
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(u(4.0))
            .pl(u(16.0))
            .pr(u(10.0))
            .py(u(6.0))
            .bg(p.surface_raised)
            .rounded_t(u(if inline { 8.0 } else { 12.0 }))
            .child(
                div()
                    .id("composer-title")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(u(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .when(minimized, |d| d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.toggle_minimized(cx))))
                    .child(title),
            )
            .when(!inline, |d| {
                d.child(
                    tool_button("composer-min", ic::DASH, 28.0, 16.0, p)
                        .tooltip(tooltip(t("composer.minimize")))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_minimized(cx))),
                )
                .child(
                    tool_button("composer-max", ic::EXPAND, 28.0, 15.0, p)
                        .tooltip(tooltip(if maximized { t("composer.exitFullScreen") } else { t("composer.fullScreen") }))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_maximized(cx))),
                )
            })
            .child(
                tool_button("composer-close", ic::CLOSE, 28.0, 16.0, p)
                    .tooltip(tooltip(t("composer.close")))
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            )
    }

    fn sender_row(&self, p: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let pickable = self.pickable();
        if pickable.is_empty() {
            return None;
        }
        let current = gn_core::send_as::find_alias(&self.aliases, &self.draft.from);
        let shown = match &current {
            Some(a) => format_address(Some(&a.display_name), &a.email),
            None => self.draft.from.clone(),
        };
        let open = self.menu == Menu::From;
        let from = self.draft.from.to_lowercase();
        Some(
            field_row(p)
                .child(field_label(t("composer.from"), p))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .id("composer-from")
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(u(4.0))
                                .cursor_pointer()
                                .text_size(u(14.0))
                                .tooltip(tooltip(t("composer.fromAddress")))
                                .child(div().min_w_0().truncate().child(shown))
                                .child(icon(ic::CHEVRON_DOWN, 16.0).text_color(p.text2))
                                .on_click(cx.listener(|this, _, _, cx| this.set_menu(Menu::From, cx))),
                        )
                        .when(open, |d| {
                            d.child(
                                deferred(
                                    menu_surface(p)
                                        .absolute()
                                        .top(u(28.0))
                                        .left_0()
                                        .min_w(u(280.0))
                                        .py(u(4.0))
                                        .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_menu(cx)))
                                        .children(pickable.into_iter().map(|a| {
                                            let email = a.email.clone();
                                            let checked = a.email.to_lowercase() == from;
                                            menu_item(
                                                SharedString::from(format!("from-{}", a.email)),
                                                None,
                                                format_address(Some(&a.display_name), &a.email),
                                                checked,
                                                p,
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| this.change_from(&email, cx)))
                                        })),
                                )
                                .with_priority(8),
                            )
                        }),
                ),
        )
    }

    fn recipient_rows(&self, p: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        let (show_cc, show_bcc) = (self.show_cc, self.show_bcc);
        let link = |id: &'static str, label: String| {
            div().id(id).px(u(4.0)).rounded(u(4.0)).cursor_pointer().text_size(u(13.0)).text_color(p.text2).hover(move |s| s.text_color(p.text1)).child(label)
        };
        rows.push(
            field_row(p)
                .child(field_label(t("composer.to"), p))
                .child(self.to.clone())
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(u(4.0))
                        .pl(u(8.0))
                        .when(!show_cc, |d| d.child(link("show-cc", t("composer.cc")).on_click(cx.listener(|this, _, _, cx| {
                            this.show_cc = true;
                            cx.notify();
                        }))))
                        .when(!show_bcc, |d| d.child(link("show-bcc", t("composer.bcc")).on_click(cx.listener(|this, _, _, cx| {
                            this.show_bcc = true;
                            cx.notify();
                        }))))
                        .child(
                            tool_button("add-recipients", ic::PERSON_ADD, 28.0, 18.0, p)
                                .tooltip(tooltip(t("composer.addRecipients")))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_cc = true;
                                    this.show_bcc = true;
                                    cx.notify();
                                })),
                        ),
                )
                .into_any_element(),
        );
        if show_cc {
            rows.push(field_row(p).child(field_label(t("composer.cc"), p)).child(self.cc.clone()).into_any_element());
        }
        if show_bcc {
            rows.push(field_row(p).child(field_label(t("composer.bcc"), p)).child(self.bcc.clone()).into_any_element());
        }
        rows
    }

    fn attachment_row(&self, p: Palette, cx: &mut Context<Self>) -> Option<Div> {
        if self.draft.attachments.is_empty() {
            return None;
        }
        Some(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(u(6.0))
                .py(u(8.0))
                .border_b_1()
                .border_color(p.hairline)
                .children(self.draft.attachments.iter().enumerate().map(|(i, a)| {
                    let size = format_size(base64_bytes(&a.content_base64), &i18n::translate);
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(u(6.0))
                        .max_w(u(260.0))
                        .h(u(26.0))
                        .pl(u(8.0))
                        .pr(u(4.0))
                        .rounded_full()
                        .border_1()
                        .border_color(p.hairline_strong)
                        .text_size(u(12.0))
                        .child(icon(ic::ATTACH, 14.0).text_color(p.text2))
                        .child(div().min_w_0().truncate().child(a.filename.clone()))
                        .child(div().flex_none().text_color(p.text3).child(size))
                        .child(
                            div()
                                .id(SharedString::from(format!("att-x-{i}")))
                                .size(u(18.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover))
                                .tooltip(tooltip(t("composer.removeAttachment")))
                                .child(icon(ic::CLOSE, 12.0).text_color(p.text2))
                                .on_click(cx.listener(move |this, _, _, cx| this.remove_attachment(i, cx))),
                        )
                })),
        )
    }

    fn notice_row(&self, p: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let text = self.notice.clone()?;
        Some(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(u(8.0))
                .py(u(8.0))
                .border_b_1()
                .border_color(p.hairline)
                .text_size(u(13.0))
                .text_color(p.danger)
                .child(div().flex_1().min_w_0().child(text))
                .child(
                    div()
                        .id("notice-x")
                        .flex_none()
                        .px(u(4.0))
                        .rounded(u(4.0))
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.hover))
                        .tooltip(tooltip(t("composer.close")))
                        .child(icon(ic::CLOSE, 14.0).text_color(p.danger))
                        .on_click(cx.listener(|this, _, _, cx| this.set_notice(None, cx))),
                ),
        )
    }

    /// A read-only HTML block (signature or quoted original) on white, like a message body.
    fn html_block(id: &'static str, doc: &Document, max_h: f32) -> impl IntoElement + use<> {
        let images: HashMap<String, ImageSlot> = HashMap::new();
        let on_link: LinkHandler = Rc::new(|_, _, _| {});
        let env = RenderEnv::new(&images, on_link, id, rgb(0x0b57d0).into());
        div()
            .id(id)
            .max_h(u(max_h))
            .overflow_y_scroll()
            .rounded(u(4.0))
            .bg(rgb(0xffffff))
            .px(u(10.0))
            .py(u(6.0))
            .child(render_document(doc, &env))
    }

    fn extras(&self, p: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let signature = self.draft.signature_html.as_ref().and_then(|_| self.sig_doc.clone());
        let quote = self.draft.quoted_html.as_ref().and_then(|_| self.quote_doc.clone());
        if signature.is_none() && quote.is_none() {
            return None;
        }
        let mut col = div().flex_none().flex().flex_col().gap(u(6.0)).pb(u(8.0));
        if let Some(doc) = signature {
            col = col.child(
                div()
                    .relative()
                    .child(Self::html_block("composer-signature", &doc, 140.0))
                    .child(
                        div()
                            .id("signature-x")
                            .absolute()
                            .top(u(4.0))
                            .right(u(4.0))
                            .size(u(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .cursor_pointer()
                            .bg(rgb(0xf1f3f4))
                            .hover(|s| s.bg(rgb(0xdadce0)))
                            .tooltip(tooltip(t("composer.removeSignature")))
                            .child(icon(ic::CLOSE, 12.0).text_color(rgb(0x5f6368)))
                            .on_click(cx.listener(|this, _, _, cx| this.remove_signature(cx))),
                    ),
            );
        }
        if let Some(doc) = quote {
            let open = self.quote_open;
            col = col
                .child(
                    div()
                        .id("quote-toggle")
                        .self_start()
                        .px(u(8.0))
                        .py(u(2.0))
                        .rounded(u(4.0))
                        .text_size(u(12.0))
                        .text_color(p.text2)
                        .border_1()
                        .border_color(p.hairline_strong)
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.hover))
                        .child(if open { t("reader.hideQuoted") } else { t("reader.showQuoted") })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.quote_open = !this.quote_open;
                            cx.notify();
                        })),
                )
                .when(open, |d| d.child(Self::html_block("composer-quote", &doc, 260.0)));
        }
        Some(col)
    }

    fn formatting_row(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let sep = || div().w(px(1.0)).h(u(20.0)).mx(u(4.0)).flex_none().bg(p.hairline_strong);
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(u(2.0))
            .px(u(12.0))
            .py(u(6.0))
            .border_t_1()
            .border_color(p.hairline)
            .child(
                fmt_button("fmt-bold", ic::BOLD, false, p)
                    .tooltip(tooltip(t("rtt.bold")))
                    .on_click(cx.listener(|this, _, w, cx| this.wrap_selection("**", "**", w, cx))),
            )
            .child(
                fmt_button("fmt-italic", ic::ITALIC, false, p)
                    .tooltip(tooltip(t("rtt.italic")))
                    .on_click(cx.listener(|this, _, w, cx| this.wrap_selection("*", "*", w, cx))),
            )
            .child(
                fmt_button("fmt-strike", ic::STRIKETHROUGH, false, p)
                    .tooltip(tooltip(t("rtt.strikethrough")))
                    .on_click(cx.listener(|this, _, w, cx| this.wrap_selection("~~", "~~", w, cx))),
            )
            .child(sep())
            .child(
                fmt_button("fmt-bullets", ic::LIST_BULLET, false, p)
                    .tooltip(tooltip(t("rtt.bulletedList")))
                    .on_click(cx.listener(|this, _, w, cx| this.toggle_line_prefix(LinePrefix::Bullet, w, cx))),
            )
            .child(
                fmt_button("fmt-numbers", ic::LIST_NUMBER, false, p)
                    .tooltip(tooltip(t("rtt.numberedList")))
                    .on_click(cx.listener(|this, _, w, cx| this.toggle_line_prefix(LinePrefix::Numbered, w, cx))),
            )
            .child(
                fmt_button("fmt-quote", ic::QUOTE, false, p)
                    .tooltip(tooltip(t("rtt.blockquote")))
                    .on_click(cx.listener(|this, _, w, cx| this.toggle_line_prefix(LinePrefix::Quote, w, cx))),
            )
            .child(
                div()
                    .id("fmt-code")
                    .size(u(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(u(4.0))
                    .cursor_pointer()
                    .text_size(u(13.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text2)
                    .hover(move |s| s.bg(p.hover))
                    .tooltip(tooltip(t("composer.code")))
                    .child("</>")
                    .on_click(cx.listener(|this, _, w, cx| this.insert_code(w, cx))),
            )
            .child(sep())
            .child(
                fmt_button("fmt-clear", ic::REMOVE_FORMAT, false, p)
                    .tooltip(tooltip(t("rtt.removeFormatting")))
                    .on_click(cx.listener(|this, _, w, cx| this.remove_formatting(w, cx))),
            )
    }

    fn link_popover(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let can_apply = !self.link_url.read(cx).value().trim().is_empty();
        let label = |text: String| div().mb(u(4.0)).text_size(u(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.text2).child(text);
        menu_surface(p)
            .absolute()
            .bottom(u(46.0))
            .left_0()
            .w(u(300.0))
            .p(u(12.0))
            .gap(u(8.0))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_menu(cx)))
            .child(div().child(label(t("composer.linkText"))).child(Input::new(&self.link_text)))
            .child(div().child(label(t("composer.linkUrl"))).child(Input::new(&self.link_url)))
            .when(self.link_error, |d| d.child(div().text_size(u(12.0)).text_color(p.danger).child(t("composer.invalidUrl"))))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(u(8.0))
                    .child(text_button("link-cancel", t("common.cancel"), p.text2, p).on_click(cx.listener(|this, _, _, cx| this.close_menu(cx))))
                    .child(primary_button("link-apply", t("composer.applyLink"), can_apply, p).on_click(cx.listener(|this, _, w, cx| this.apply_link(w, cx)))),
            )
    }

    fn image_popover(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let can_apply = !self.image_url.read(cx).value().trim().is_empty();
        menu_surface(p)
            .absolute()
            .bottom(u(46.0))
            .left_0()
            .w(u(300.0))
            .p(u(12.0))
            .gap(u(8.0))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_menu(cx)))
            .child(div().text_size(u(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.text2).child(t("composer.imageUrl")))
            .child(Input::new(&self.image_url))
            .when(self.image_error, |d| d.child(div().text_size(u(12.0)).text_color(p.danger).child(t("composer.invalidUrl"))))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(u(8.0))
                    .child(text_button("image-cancel", t("common.cancel"), p.text2, p).on_click(cx.listener(|this, _, _, cx| this.close_menu(cx))))
                    .child(primary_button("image-apply", t("composer.applyImage"), can_apply, p).on_click(cx.listener(|this, _, w, cx| this.apply_image(w, cx)))),
            )
    }

    fn emoji_popover(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        menu_surface(p)
            .absolute()
            .bottom(u(46.0))
            .left_0()
            .w(u(220.0))
            .p(u(8.0))
            .flex_row()
            .flex_wrap()
            .gap(u(4.0))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_menu(cx)))
            .children(EMOJI.iter().enumerate().map(|(i, e)| {
                div()
                    .id(SharedString::from(format!("emoji-{i}")))
                    .size(u(36.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(u(4.0))
                    .text_size(u(18.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.hover))
                    .child(*e)
                    .on_click(cx.listener(move |this, _, w, cx| this.insert_emoji(e, w, cx)))
            }))
    }

    fn more_menu(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let labels_open = self.labels_open;
        let selected = self.draft.label_ids.len();
        let labels = self.labels.clone();
        let chosen = self.draft.label_ids.clone();
        let separator = || div().my(u(6.0)).h(px(1.0)).bg(p.hairline);
        menu_surface(p)
            .absolute()
            .bottom(u(46.0))
            .right_0()
            .min_w(u(240.0))
            .py(u(6.0))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_menu(cx)))
            .child(
                menu_item("more-full", Some(ic::EXPAND), t("composer.fullScreenDefault"), self.maximized, p).on_click(cx.listener(|this, _, _, cx| {
                    this.menu = Menu::None;
                    this.toggle_maximized(cx);
                })),
            )
            .child(
                menu_item("more-plain", Some(ic::PLAIN_TEXT), t("composer.plainTextMode"), self.draft.plain_text, p)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_plain_text(cx))),
            )
            .child(separator())
            .child(
                menu_item("more-print", Some(ic::PRINT), t("composer.print"), false, p).on_click(cx.listener(|this, _, _, cx| {
                    this.menu = Menu::None;
                    this.print(cx);
                })),
            )
            .child(separator())
            .child(
                div()
                    .id("more-labels")
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(12.0))
                    .px(u(16.0))
                    .py(u(8.0))
                    .text_size(u(14.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.hover))
                    .tooltip(tooltip(t("composer.labels")))
                    .child(icon(ic::TAG, 17.0).text_color(p.text2))
                    .child(div().flex_1().child(t("composer.labels")))
                    .when(selected > 0, |d| d.child(div().text_size(u(12.0)).text_color(p.text3).child(selected.to_string())))
                    .child(icon(if labels_open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 16.0).text_color(p.text2))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_labels(cx))),
            )
            // The list opens in place below its row rather than as a flyout beside the menu, which
            // could run outside the window.
            .when(labels_open, |d| {
                d.child(
                    div()
                        .id("more-labels-list")
                        .max_h(u(192.0))
                        .overflow_y_scroll()
                        .border_y_1()
                        .border_color(p.hairline)
                        .bg(p.hover)
                        .py(u(4.0))
                        .when(labels.is_empty(), |d| d.child(div().px(u(16.0)).py(u(8.0)).text_size(u(14.0)).text_color(p.text3).child(t("composer.noLabels"))))
                        .children(labels.into_iter().map(|l| {
                            let on = chosen.contains(&l.id);
                            let id = l.id.clone();
                            div()
                                .id(SharedString::from(format!("label-{}", l.id)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(u(12.0))
                                .pl(u(40.0))
                                .pr(u(16.0))
                                .py(u(8.0))
                                .text_size(u(14.0))
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hover))
                                .child(div().flex_1().min_w_0().truncate().child(l.name))
                                .when(on, |d| d.child(icon(ic::CHECK, 16.0).text_color(p.accent)))
                                .on_click(cx.listener(move |this, _, _, cx| this.toggle_label(&id, cx)))
                        })),
                )
            })
    }

    fn bottom_bar(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let menu = self.menu;
        let plain = self.draft.plain_text;
        let active = |on: bool| move |d: Stateful<Div>| if on { d.bg(p.hover) } else { d };
        let tool = |id: &'static str, glyph: &'static str, tip: String, on: bool| {
            active(on)(tool_button(id, glyph, 32.0, 19.0, p).tooltip(tooltip(tip)))
        };
        let has_signature = gn_core::send_as::find_alias(&self.aliases, &self.draft.from).is_some_and(|a| !a.signature.trim().is_empty())
            || self.draft.signature_html.is_some()
            || self.new_signature.is_some();
        let send = div()
            .relative()
            .flex_none()
            .mr(u(6.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .overflow_hidden()
                    .rounded(u(18.0))
                    .bg(p.accent)
                    .text_color(p.on_accent)
                    .child(
                        div()
                            .id("composer-send")
                            .px(u(20.0))
                            .py(u(8.0))
                            .text_size(u(14.0))
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.9))
                            .child(t("composer.send"))
                            .on_click(cx.listener(|this, _, w, cx| this.send(w, cx))),
                    )
                    .child(div().w(px(1.0)).bg(hsla(0.0, 0.0, 1.0, 0.3)))
                    .child(
                        div()
                            .id("composer-send-more")
                            .flex()
                            .items_center()
                            .px(u(6.0))
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.9))
                            .tooltip(tooltip(t("composer.moreSendOptions")))
                            .child(icon(ic::CHEVRON_DOWN, 16.0).text_color(p.on_accent))
                            .on_click(cx.listener(|this, _, _, cx| this.set_menu(Menu::Send, cx))),
                    ),
            )
            .when(menu == Menu::Send, |d| {
                d.child(
                    deferred(
                        menu_surface(p)
                            .absolute()
                            .bottom(u(46.0))
                            .left_0()
                            .min_w(u(180.0))
                            .py(u(4.0))
                            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_menu(cx)))
                            .child(menu_item("send-now", None, t("composer.sendNow"), false, p).on_click(cx.listener(|this, _, w, cx| {
                                this.menu = Menu::None;
                                this.send(w, cx);
                            }))),
                    )
                    .with_priority(8),
                )
            });

        let wrap_popover = |id: &'static str, button: Stateful<Div>, open: bool, content: Option<AnyElement>| {
            div().id(id).relative().flex_none().child(button).when_some(content.filter(|_| open), |d, c| d.child(deferred(c).with_priority(8)))
        };

        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(u(2.0))
            .px(u(8.0))
            .py(u(10.0))
            .child(send)
            .when(!plain, |d| {
                d.child(
                    div().w(u(32.0)).h(u(32.0)).flex_none().child(
                        div()
                            .id("composer-aa")
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .cursor_pointer()
                            .text_size(u(15.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if self.show_formatting { p.text1 } else { p.text2 })
                            .when(self.show_formatting, |d| d.bg(p.hover))
                            .hover(move |s| s.bg(p.hover))
                            .tooltip(tooltip(t("rtt.formatting")))
                            .child("Aa")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_formatting = !this.show_formatting;
                                cx.notify();
                            })),
                    ),
                )
            })
            .child(tool("composer-attach", ic::ATTACH, t("composer.attach"), false).on_click(cx.listener(|this, _, w, cx| this.pick_files(w, cx))))
            .child(wrap_popover(
                "wrap-link",
                tool("composer-link", ic::LINK, t("composer.insertLink"), menu == Menu::Link).on_click(cx.listener(|this, _, w, cx| this.open_link(w, cx))),
                menu == Menu::Link,
                Some(self.link_popover(p, cx).into_any_element()),
            ))
            .child(wrap_popover(
                "wrap-emoji",
                tool("composer-emoji", ic::EMOJI, t("composer.insertEmoji"), menu == Menu::Emoji).on_click(cx.listener(|this, _, _, cx| this.set_menu(Menu::Emoji, cx))),
                menu == Menu::Emoji,
                Some(self.emoji_popover(p, cx).into_any_element()),
            ))
            .child(tool("composer-drive", ic::DRIVE, t("composer.insertFromDrive"), self.modal_is_drive()).on_click(cx.listener(|this, _, w, cx| this.open_drive(w, cx))))
            .child(wrap_popover(
                "wrap-image",
                tool("composer-image", ic::IMAGE, t("composer.insertPhoto"), menu == Menu::Image).on_click(cx.listener(|this, _, w, cx| this.open_image(w, cx))),
                menu == Menu::Image,
                Some(self.image_popover(p, cx).into_any_element()),
            ))
            .child(
                div()
                    .when(!has_signature, |d| d.opacity(0.4))
                    .child(tool("composer-signature", ic::PEN, t("composer.insertSignature"), false).on_click(cx.listener(|this, _, _, cx| {
                        let sig = this.new_signature.clone();
                        this.insert_signature(sig, cx);
                    }))),
            )
            .child(
                div().relative().flex_none().child(tool("composer-layout", ic::LAYOUT, t("composer.selectLayout"), self.modal_is_layout()).on_click(cx.listener(|this, _, w, cx| this.open_layouts(w, cx)))).child(
                    div().absolute().top(u(6.0)).right(u(6.0)).size(u(6.0)).rounded_full().bg(p.accent),
                ),
            )
            .child(tool("composer-slots", ic::CALENDAR_ADD, t("composer.proposeTimes"), self.modal_is_slots()).on_click(cx.listener(|this, _, w, cx| this.open_slots(w, cx))))
            .child(wrap_popover(
                "wrap-more",
                tool("composer-more", ic::DOTS_VERTICAL, t("composer.moreOptions"), menu == Menu::More).on_click(cx.listener(|this, _, _, cx| this.set_menu(Menu::More, cx))),
                menu == Menu::More,
                Some(self.more_menu(p, cx).into_any_element()),
            ))
            .child(div().flex_1())
            .child(tool("composer-discard", ic::TRASH, t("composer.discard"), false).on_click(cx.listener(|this, _, _, cx| this.discard(cx))))
    }

    /// The window geometry of the root element per chrome state. An inline reply is a block in the
    /// reader's flow and takes no positioning.
    fn frame(&self, p: Palette) -> Div {
        let base = div().flex().flex_col().bg(p.surface).text_color(p.text1).occlude();
        if self.inline {
            base.relative().w_full().rounded(u(8.0)).border_1().border_color(p.hairline_strong)
        } else if self.maximized {
            base.relative().w(u(750.0)).max_w(relative(0.94)).h(relative(0.85)).max_h(u(860.0)).rounded(u(12.0)).shadow_lg().border_1().border_color(p.hairline_strong)
        } else if self.minimized {
            base.relative().w(u(320.0)).rounded_t(u(12.0)).shadow_lg().border_1().border_color(p.hairline_strong)
        } else {
            base.relative().w(u(560.0)).max_w(relative(0.96)).h(u(600.0)).max_h(relative(1.0)).rounded_t(u(12.0)).shadow_lg().border_1().border_color(p.hairline_strong)
        }
    }
}

impl Render for ComposerView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let group = SharedString::from(format!("composer-{}", cx.entity_id().as_u64()));
        let subject = self.subject.read(cx).value().to_string();
        let title = if subject.trim().is_empty() { t("composer.newMessage") } else { subject };
        let weak = cx.weak_entity();
        let plain = self.draft.plain_text;

        let mut frame = self
            .frame(p)
            .group(group.clone())
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" && this.menu != Menu::None {
                    this.close_menu(cx);
                    cx.stop_propagation();
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| this.add_paths(paths.paths().to_vec(), cx)))
            .child(self.header(title, p, cx));

        if !self.minimized {
            let body_height = if self.inline { div().h(u(220.0)).flex_none() } else { div().flex_1().min_h_0() };
            let body = body_height.text_size(u(14.0)).child(
                Textarea::new(&self.body)
                    .appearance(false)
                    .bordered(false)
                    .h(relative(1.0))
                    .on_paste(move |item, _, cx| weak.update(cx, |this, cx| this.handle_paste(item, cx)).unwrap_or(false)),
            );
            let fields = div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .px(u(16.0))
                .children(self.sender_row(p, cx))
                .children(self.recipient_rows(p, cx))
                .child(
                    field_row(p).child(
                        div().flex_1().min_w_0().text_size(u(14.0)).child(Input::new(&self.subject).appearance(false).bordered(false).focus_bordered(false)),
                    ),
                )
                .children(self.notice_row(p, cx))
                .children(self.attachment_row(p, cx))
                .child(body)
                .children(self.extras(p, cx));
            frame = frame
                .child(fields)
                .when(self.show_formatting && !plain, |d| d.child(self.formatting_row(p, cx)))
                .child(self.bottom_bar(p, cx));
        }

        // The drop hint, shown only while files are dragged over the composer.
        frame.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .invisible()
                .group_drag_over::<ExternalPaths>(group, |s| s.visible())
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(8.0))
                .border_2()
                .border_color(p.accent)
                .bg(p.surface.opacity(0.85))
                .text_size(u(14.0))
                .font_weight(FontWeight::MEDIUM)
                .child(t("composer.dropFiles")),
        )
    }
}
