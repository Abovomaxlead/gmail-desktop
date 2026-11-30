//! Shared plumbing for the wry (WebView2) child webviews embedded in the GPUI window.
//!
//! * **Parent handle.** `gpui::Window` implements `raw_window_handle::HasWindowHandle`, so the window's
//!   HWND is read straight from it ([`hwnd_of`]). Webviews are then built on a [`NativeParent`] wrapping
//!   that HWND instead of on the `&Window`: building a WebView2 blocks while it pumps messages, and doing
//!   that inside a gpui `update`/draw (where the app is mutably borrowed) would let a nested foreground
//!   task re-enter gpui. With a plain HWND the build runs from a spawned task with no borrow held.
//! * **Profiles.** Panes share one persistent profile (`%APPDATA%/gmail-native/webview`, so Google sign-in
//!   sticks); local content (attachment preview, print) gets its own (`webview-local`) so it never sees
//!   Google cookies. Each webview owns its `WebContext` (same data dir = same browser process).
//! * **Bounds.** gpui reports logical pixels relative to the client area; WebView2 children are placed in
//!   physical pixels relative to the parent's client area ([`physical_rect`]).

use std::num::NonZeroIsize;
use std::path::PathBuf;

use gpui_kit::{Bounds, Pixels, Window};
use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::{Rect, WebContext, WebView};

/// The window's HWND (as an integer), or `None` when the platform handle is not Win32.
pub fn hwnd_of(window: &Window) -> Option<isize> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

/// An HWND usable as a wry parent without borrowing the gpui `Window`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeParent(NonZeroIsize);

impl NativeParent {
    pub fn of(window: &Window) -> Option<Self> {
        NonZeroIsize::new(hwnd_of(window)?).map(Self)
    }

    pub fn from_hwnd(hwnd: NonZeroIsize) -> Self {
        Self(hwnd)
    }

    pub fn hwnd(self) -> isize {
        self.0.get()
    }
}

impl HasWindowHandle for NativeParent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: the HWND is the live top-level gpui window; webviews are dropped before it closes
        // (they live in entities owned by that window).
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(self.0))) })
    }
}

/// Which persistent WebView2 profile a webview uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// Chat/Meet/Calendar: the signed-in Google session.
    Google,
    /// Attachment preview and printing: local content only.
    Local,
}

fn app_data_dir() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("gmail-native")
}

/// The profile directory (created on demand by WebView2).
pub fn profile_dir(profile: Profile) -> PathBuf {
    app_data_dir().join(match profile {
        Profile::Google => "webview",
        Profile::Local => "webview-local",
    })
}

/// A webview together with the context that must outlive it.
pub struct Web {
    pub view: WebView,
    _context: Box<WebContext>,
}

impl Web {
    /// A fresh context for `profile`; build the webview from `WebViewBuilder::new_with_web_context`.
    pub fn context(profile: Profile) -> Box<WebContext> {
        Box::new(WebContext::new(Some(profile_dir(profile))))
    }

    pub fn new(view: WebView, context: Box<WebContext>) -> Self {
        Self { view, _context: context }
    }
}

/// A gpui logical-pixel rectangle as a physical wry rectangle (rounded to whole pixels).
pub fn physical_rect(bounds: Bounds<Pixels>, scale: f32) -> Rect {
    let px = |v: Pixels| (f32::from(v) * scale).round();
    Rect {
        position: PhysicalPosition::new(px(bounds.origin.x) as i32, px(bounds.origin.y) as i32).into(),
        size: PhysicalSize::new(px(bounds.size.width).max(0.0) as u32, px(bounds.size.height).max(0.0) as u32).into(),
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{point, px, size};

    use super::*;

    #[test]
    fn rect_scales_to_physical_pixels() {
        let r = physical_rect(Bounds::new(point(px(68.0), px(12.0)), size(px(500.0), px(300.0))), 1.5);
        assert_eq!(r.position.to_physical::<i32>(1.0), PhysicalPosition::new(102, 18));
        assert_eq!(r.size.to_physical::<u32>(1.0), PhysicalSize::new(750, 450));
    }

    #[test]
    fn negative_sizes_clamp_to_zero() {
        let r = physical_rect(Bounds::new(point(px(0.0), px(0.0)), size(px(-5.0), px(10.0))), 1.0);
        assert_eq!(r.size.to_physical::<u32>(1.0), PhysicalSize::new(0, 10));
    }
}
