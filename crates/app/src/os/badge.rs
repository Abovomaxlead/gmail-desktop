//! The taskbar unread badge. Port of `lib/badge.ts` + `lib/unreadBadge.ts` + the `badge:set` IPC: the
//! per-account unread counts are aggregated over the badge-enabled accounts
//! (`gn_core::unread_badge::aggregate_unread_badge`) and shown as a Windows taskbar overlay icon — a
//! filled red circle (`#d93025`) with the count in bold white, capped `99+` (`badge_text`) — with an
//! "N unread" description; zero clears the overlay.
//!
//! The counts come straight from `MailBackend::unread_counts` (a local read) and are refreshed, debounced,
//! on every `StoreChanged`, account change and once shortly after start (the taskbar button may not
//! exist yet when the first count lands). The icon is composed in software ([`compose_icon`]: an
//! anti-aliased disc with a GDI-rendered glyph mask blended on top) and turned into an `HICON` for
//! `ITaskbarList3::SetOverlayIcon`.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gn_core::BackendEvent;
use gn_core::unread_badge::{aggregate_unread_badge, badge_text};
use gpui_kit::*;
use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CLIP_DEFAULT_PRECIS, CreateBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, FF_DONTCARE, GetTextExtentPoint32W, HGDIOBJ, OUT_DEFAULT_PRECIS, SelectObject, SetBkMode, SetTextColor, TRANSPARENT, TextOutW, VARIABLE_PITCH,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyIcon, HICON, ICONINFO};
use windows::core::{PCWSTR, w};

use crate::app::{MailApp, MailAppEvent};
use crate::i18n::t_args;

const ICON_SIZE: i32 = 32;
/// `#d93025` as (r, g, b).
const RED: (u8, u8, u8) = (0xd9, 0x30, 0x25);
const DEBOUNCE_MS: u64 = 300;

/// Glyph pixel height: 20px for one or two characters, 15px for `99+` (as in `renderBadgeIcon`).
fn font_px(text: &str) -> i32 {
    if text.chars().count() > 2 { 15 } else { 20 }
}

/// Composes the badge as straight-alpha BGRA, `size` x `size`: an anti-aliased red disc with `mask`
/// (per-pixel glyph coverage, 0..=255) blended over it in white.
pub fn compose_icon(size: usize, mask: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; size * size * 4];
    let c = size as f32 / 2.0;
    for y in 0..size {
        for x in 0..size {
            // Coverage of the pixel by the disc: signed distance to the edge, clamped to a 1px ramp.
            let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt();
            let disc = (c - d + 0.5).clamp(0.0, 1.0);
            let glyph = mask.get(y * size + x).copied().unwrap_or(0) as f32 / 255.0;
            let blend = |channel: u8| (channel as f32 * (1.0 - glyph) + 255.0 * glyph).round() as u8;
            let i = (y * size + x) * 4;
            out[i] = blend(RED.2);
            out[i + 1] = blend(RED.1);
            out[i + 2] = blend(RED.0);
            out[i + 3] = (disc * 255.0).round() as u8;
        }
    }
    out
}

/// Renders `text` white on black with GDI (grayscale anti-aliasing) and returns the coverage mask.
fn glyph_mask(text: &str) -> Option<Vec<u8>> {
    let size = ICON_SIZE;
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size, biHeight: -size, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(dc);
            return None;
        };
        let old_bitmap = SelectObject(dc, HGDIOBJ(bitmap.0));
        let font = CreateFontW(-font_px(text), 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, (VARIABLE_PITCH.0 | FF_DONTCARE.0) as u32, w!("Segoe UI"));
        let old_font = SelectObject(dc, HGDIOBJ(font.0));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00ff_ffff));
        let mut extent = Default::default();
        let _ = GetTextExtentPoint32W(dc, &wide, &mut extent);
        // Centred, one pixel low (`size / 2 + 1` with a middle baseline in the original).
        let _ = TextOutW(dc, (size - extent.cx) / 2, (size - extent.cy) / 2 + 1, &wide);
        let pixels = std::slice::from_raw_parts(bits as *const u8, (size * size * 4) as usize);
        let mask = pixels.as_chunks::<4>().0.iter().map(|px| px[1]).collect();
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(HGDIOBJ(font.0));
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        Some(mask)
    }
}

/// Builds the overlay `HICON` for `text` (caller destroys it).
fn badge_icon(text: &str) -> Option<HICON> {
    let size = ICON_SIZE;
    let bgra = compose_icon(size as usize, &glyph_mask(text)?);
    unsafe {
        let color = CreateBitmap(size, size, 1, 32, Some(bgra.as_ptr().cast()));
        let mask = CreateBitmap(size, size, 1, 1, None);
        let info = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(HGDIOBJ(color.0));
        let _ = DeleteObject(HGDIOBJ(mask.0));
        icon
    }
}

/// Shows `total` as the taskbar overlay of `hwnd` (0 clears it); `false` when the shell refused it.
pub fn set_overlay(hwnd: isize, total: u32) -> bool {
    let text = badge_text(total);
    let description: Vec<u16> = if total > 0 { t_args("account.unread", &[("count", &total.to_string())]) } else { String::new() }.encode_utf16().chain(Some(0)).collect();
    let icon = if text.is_empty() { None } else { badge_icon(&text) };
    if !text.is_empty() && icon.is_none() {
        log::warn!("could not render the taskbar badge icon");
        return false;
    }
    unsafe {
        let taskbar: windows::core::Result<ITaskbarList3> = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER);
        let result = taskbar.and_then(|tb| {
            tb.HrInit()?;
            tb.SetOverlayIcon(HWND(hwnd as *mut _), icon.unwrap_or_default(), PCWSTR(description.as_ptr()))
        });
        if let Err(e) = &result {
            log::debug!("taskbar overlay not set: {e}");
        }
        if let Some(icon) = icon {
            let _ = DestroyIcon(icon);
        }
        result.is_ok()
    }
}

struct BadgeSync {
    /// Latest refresh request; older debounce timers drop out.
    generation: Cell<u64>,
    last: Cell<Option<u32>>,
}

fn refresh(app: &Entity<MailApp>, hwnd: isize, state: &Rc<BadgeSync>, cx: &mut App) {
    let id = state.generation.get() + 1;
    state.generation.set(id);
    let (app, state) = (app.clone(), state.clone());
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(DEBOUNCE_MS)).await;
        if state.generation.get() != id {
            return;
        }
        let backend = app.read_with(cx, |app, _| app.backend().clone());
        let counts = match cx.background_spawn(async move { backend.unread_counts() }).await {
            Ok(counts) => counts,
            Err(e) => {
                log::debug!("badge: unread counts unavailable: {e:#}");
                return;
            }
        };
        let counts: HashMap<i64, u32> = counts.into_iter().collect();
        let total = app.read_with(cx, |app, _| aggregate_unread_badge(app.accounts(), &counts));
        // The same total is re-applied on the delayed start-up refresh only if it never landed.
        if state.last.get() != Some(total) {
            set_overlay(hwnd, total);
            state.last.set(Some(total));
        }
    })
    .detach();
}

pub fn install(app: &Entity<MailApp>, hwnd: isize, cx: &mut App) {
    let state = Rc::new(BadgeSync { generation: Cell::new(0), last: Cell::new(None) });
    cx.subscribe(app, {
        let state = state.clone();
        move |app, event: &MailAppEvent, cx| {
            if matches!(event, MailAppEvent::AccountChanged(_) | MailAppEvent::Backend(BackendEvent::StoreChanged(_))) {
                refresh(&app, hwnd, &state, cx);
            }
        }
    })
    .detach();
    // The taskbar button is created after the window is first shown; apply again once it exists.
    let app = app.clone();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_secs(2)).await;
        cx.update(|cx| {
            state.last.set(None);
            refresh(&app, hwnd, &state, cx);
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    fn px(icon: &[u8], x: usize, y: usize) -> [u8; 4] {
        let i = (y * ICON_SIZE as usize + x) * 4;
        [icon[i], icon[i + 1], icon[i + 2], icon[i + 3]]
    }

    #[test]
    fn disc_is_red_inside_and_transparent_outside() {
        let icon = compose_icon(ICON_SIZE as usize, &[]);
        assert_eq!(icon.len(), 32 * 32 * 4);
        // BGRA of #d93025 at the centre, fully opaque.
        assert_eq!(px(&icon, 16, 16), [0x25, 0x30, 0xd9, 255]);
        // The square's corner is outside the circle.
        assert_eq!(px(&icon, 0, 0)[3], 0);
        assert_eq!(px(&icon, 31, 31)[3], 0);
        // Edge pixels are anti-aliased (partial alpha somewhere along the rim).
        assert!((0..32).any(|x| (1..255).contains(&(px(&icon, x, 1)[3] as u32))));
    }

    #[test]
    fn glyph_mask_blends_white_over_the_disc() {
        let mut mask = vec![0u8; 32 * 32];
        mask[16 * 32 + 16] = 255;
        mask[16 * 32 + 17] = 128;
        let icon = compose_icon(32, &mask);
        assert_eq!(px(&icon, 16, 16), [255, 255, 255, 255]);
        let half = px(&icon, 17, 16);
        assert!(half[2] > 0xd9 && half[2] < 255, "half-covered glyph blends: {half:?}");
    }

    #[test]
    fn gdi_renders_the_count_inside_the_disc() {
        let mask = glyph_mask("42").expect("GDI glyph mask");
        let at = |x: usize, y: usize| mask[y * 32 + x];
        assert!(mask.iter().any(|&v| v > 200), "some pixels are fully covered");
        assert!((0..32).all(|i| at(i, 0) == 0 && at(i, 31) == 0 && at(0, i) == 0 && at(31, i) == 0));
        let icon = badge_icon("42").expect("HICON");
        unsafe {
            let _ = DestroyIcon(icon);
        }
    }

    #[test]
    fn glyph_size_follows_the_text_length() {
        assert_eq!(font_px("7"), 20);
        assert_eq!(font_px("42"), 20);
        assert_eq!(font_px("99+"), 15);
    }

    #[test]
    fn text_is_capped_and_empty_for_zero() {
        assert_eq!(badge_text(0), "");
        assert_eq!(badge_text(99), "99");
        assert_eq!(badge_text(100), "99+");
    }
}
