//! Windows integration around the GPUI window: the attachment preview modal ([`preview`]), printing
//! ([`print`]), the taskbar unread badge ([`badge`]), notification sounds ([`sound`]), raising the
//! window ([`front`]) and the shared wry/WebView2 plumbing ([`webview`]). The embedded Google panes live
//! in `crate::panes` and use the same plumbing.
//!
//! [`install`] wires all of it to the main window; everything reacts to `MailAppEvent`s.

pub mod badge;
pub mod front;
pub mod preview;
pub mod print;
pub mod sound;
pub mod webview;

use gpui_kit::*;

use crate::app::MailApp;

pub use preview::is_open as preview_is_open;
pub use print::print_thread;
pub use sound::play_sound;

/// Wires the OS integrations to `app`, shown in `window`. Call once, before the first frame.
pub fn install(app: &Entity<MailApp>, window: &mut Window, cx: &mut App) {
    preview::install(app, cx);
    sound::install(app, cx);
    crate::panes::install(app, cx);
    match webview::hwnd_of(window) {
        Some(hwnd) => {
            print::install(app, hwnd, cx);
            badge::install(app, hwnd, cx);
            front::install(app, hwnd, cx);
        }
        None => log::warn!("the window has no Win32 handle; taskbar badge, printing and focus handling are off"),
    }
}
