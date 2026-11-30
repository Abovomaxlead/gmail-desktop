//! Design tokens: the light/dark palette from `index.css` (`--bg`, `--surface`, `--text-1`, ...) as a
//! gpui global, resolved from `Settings` (theme, accent) and the OS appearance. [`apply`] also mirrors
//! the palette onto the gpui-component theme so stock widgets (scrollbars, tooltips) match, and
//! [`u`] converts design pixels to rems so the whole UI scales with `Settings.ui_scale`.

use gn_core::settings::Settings;
use gn_core::theme::{ResolvedTheme, resolve_theme};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

/// Design pixels as rems (the window rem size is 16px * ui scale), so every size scales together.
pub fn u(px_value: f32) -> Rems {
    rems(px_value / 16.0)
}

fn hex(v: u32) -> Hsla {
    rgb(v).into()
}

fn hexa(v: u32) -> Hsla {
    rgba(v).into()
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub accent: Hsla,
    /// Accent at ~8% opacity (design accent+'14').
    pub accent_soft: Hsla,
    /// Accent at ~13% opacity (active sidebar row).
    pub accent_row: Hsla,
    /// App shell background.
    pub bg: Hsla,
    /// Cards, main pane, menus, dialogs.
    pub surface: Hsla,
    /// Read rows, compose header, search resting.
    pub surface_raised: Hsla,
    pub text1: Hsla,
    pub text2: Hsla,
    pub text3: Hsla,
    /// Subtle dividers.
    pub hairline: Hsla,
    /// Control borders, menu borders.
    pub hairline_strong: Hsla,
    /// Neutral hover tint.
    pub hover: Hsla,
    /// Checkbox-selected list row.
    pub row_selected: Hsla,
    /// Currently-open list row.
    pub row_open: Hsla,
    pub danger: Hsla,
    pub on_accent: Hsla,
    /// Toast chip: stays dark in both themes.
    pub toast_bg: Hsla,
}

impl Global for Palette {}

impl Palette {
    pub fn new(theme: ResolvedTheme, accent_rgb: u32) -> Self {
        let accent = hex(accent_rgb);
        let accent_soft = hex(accent_rgb).opacity(0x14 as f32 / 255.0);
        let accent_row = hex(accent_rgb).opacity(0.13);
        match theme {
            ResolvedTheme::Light => Self {
                dark: false,
                accent,
                accent_soft,
                accent_row,
                bg: hex(0xf6f8fc),
                surface: hex(0xffffff),
                surface_raised: hex(0xf2f6fc),
                text1: hex(0x202124),
                text2: hex(0x5f6368),
                text3: hex(0x80868b),
                hairline: hex(0xf1f3f4),
                hairline_strong: hex(0xdadce0),
                hover: hexa(0x2021240f),
                row_selected: hex(0xc2dbff),
                row_open: hex(0xe8f0fe),
                danger: hex(0xd93025),
                on_accent: hex(0xffffff),
                toast_bg: hex(0x323639),
            },
            ResolvedTheme::Dark => Self {
                dark: true,
                accent,
                accent_soft,
                accent_row,
                bg: hex(0x17181b),
                surface: hex(0x202124),
                surface_raised: hex(0x292a2d),
                text1: hex(0xe8eaed),
                text2: hex(0x9aa0a6),
                text3: hex(0x80868b),
                hairline: hex(0x2f3134),
                hairline_strong: hex(0x5f6368),
                hover: hexa(0xe8eaed14),
                row_selected: hexa(0x8ab4f83d),
                row_open: hexa(0x8ab4f81f),
                danger: hex(0xf28b82),
                on_accent: hex(0xffffff),
                toast_bg: hex(0x323639),
            },
        }
    }

    pub fn resolve(settings: &Settings, os_dark: bool) -> Self {
        Self::new(resolve_theme(settings.theme, os_dark), settings.accent.rgb())
    }
}

/// The current palette (set by [`apply`]; a light default exists before the first call).
pub fn pal(cx: &App) -> Palette {
    cx.try_global::<Palette>().copied().unwrap_or_else(|| Palette::new(ResolvedTheme::Light, 0x0b57d0))
}

pub fn os_prefers_dark(cx: &App) -> bool {
    matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

/// Re-resolves the palette from `settings` and pushes it to the component theme. Call again whenever
/// `Settings.theme`/`accent` change or the OS appearance flips.
pub fn apply(settings: &Settings, cx: &mut App) {
    let p = Palette::resolve(settings, os_prefers_dark(cx));
    cx.set_global(p);
    Theme::change(if p.dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    Theme::update(cx, |theme| {
        theme.font_family = "Segoe UI".into();
        theme.colors.background = p.surface;
        theme.colors.foreground = p.text1;
        theme.colors.muted_foreground = p.text2;
        theme.colors.border = p.hairline_strong;
        theme.colors.primary = p.accent;
        theme.colors.primary_foreground = p.on_accent;
        theme.colors.link = p.accent;
        theme.colors.popover = p.surface;
        theme.colors.popover_foreground = p.text1;
        theme.colors.list_hover = p.hover;
    });
}

/// Applies `Settings.ui_scale` to a window (rem size = 16px * zoom).
pub fn apply_ui_scale(settings: &Settings, window: &mut Window) {
    window.set_rem_size(px(16.0 * gn_core::settings::ui_zoom(settings.ui_scale)));
}
