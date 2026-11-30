//! The About block at the bottom of the App tab: app name, version and the "What's new" changelog
//! parsed from `docs/CHANGELOG.md` (embedded at compile time), newest entry expanded and older ones
//! revealed on demand.

use std::sync::LazyLock;

use gn_core::changelog::{ChangelogEntry, parse_changelog};
use gpui_kit::*;

use crate::i18n::{t, t_args};
use crate::theme::{Palette, u};

static ENTRIES: LazyLock<Vec<ChangelogEntry>> = LazyLock::new(|| parse_changelog(include_str!("../../../../docs/CHANGELOG.md")));

/// The app version shown in the About block.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

fn entry_block(entry: &ChangelogEntry, p: Palette) -> Div {
    let title = if entry.date.is_empty() { entry.version.clone() } else { format!("{} — {}", entry.version, entry.date) };
    div()
        .mb(u(20.0))
        .child(div().mb(u(8.0)).text_size(u(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.text1).child(title))
        .children(entry.groups.iter().map(|g| {
            div()
                .mb(u(10.0))
                .when_group_title(&g.title, p)
                .children(g.items.iter().map(|item| {
                    div()
                        .flex()
                        .flex_row()
                        .gap(u(8.0))
                        .pl(u(6.0))
                        .text_size(u(13.0))
                        .line_height(relative(1.6))
                        .text_color(p.text1)
                        .child(div().flex_none().child("•"))
                        .child(div().flex_1().min_w_0().child(item.clone()))
                }))
        }))
}

trait GroupTitle: Sized {
    fn when_group_title(self, title: &str, p: Palette) -> Self;
}

impl GroupTitle for Div {
    fn when_group_title(self, title: &str, p: Palette) -> Self {
        if title.is_empty() {
            return self;
        }
        self.child(div().mb(u(4.0)).text_size(u(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.text2).child(title.to_string()))
    }
}

/// The About block. `show_older` and `on_show_older` come from the owning view.
pub fn about_section(show_older: bool, on_show_older: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static, p: Palette) -> Div {
    let (newest, older) = match ENTRIES.split_first() {
        Some((n, o)) => (Some(n), o),
        None => (None, &[][..]),
    };
    div()
        .mt(u(8.0))
        .pt(u(18.0))
        .border_t_1()
        .border_color(p.hairline_strong)
        .child(div().mb(u(16.0)).text_size(u(16.0)).text_color(p.text1).child(t("about.heading")))
        .child(
            div()
                .mb(u(24.0))
                .child(div().text_size(u(14.0)).text_color(p.text1).child("Gmail"))
                .child(div().mt(u(2.0)).text_size(u(13.0)).text_color(p.text2).child(t_args("about.version", &[("version", APP_VERSION)])))
                .child(div().mt(u(8.0)).text_size(u(13.0)).text_color(p.text2).child(t("about.devBuild"))),
        )
        .child(
            div()
                .child(div().mb(u(12.0)).text_size(u(14.0)).text_color(p.text1).child(t("about.whatsNew")))
                .children(newest.map(|e| entry_block(e, p)))
                .when(!older.is_empty() && !show_older, |d| {
                    d.child(div().id("about-show-older").cursor_pointer().text_size(u(13.0)).text_color(p.accent).child(t("about.showOlder")).on_click(on_show_older))
                })
                .when(show_older, |d| d.children(older.iter().map(|e| entry_block(e, p)))),
        )
}

use gpui_kit::prelude::FluentBuilder as _;
