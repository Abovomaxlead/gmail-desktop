//! Window behaviour: raise the main window on `BackendEvent::FocusWindow` (a notification clicked while
//! `notif_click = focus`) and `BackendEvent::OpenThread` (a notification clicked to open a thread; the
//! shell opens the thread itself). gpui's `activate_window` only asks the platform; on Windows a
//! background process is not allowed to steal the foreground, so the HWND is restored (if minimized)
//! and brought to the foreground directly, like Electron's `win.show(); win.focus()`.

use gn_core::BackendEvent;
use gpui_kit::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{BringWindowToTop, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow};

use crate::app::{MailApp, MailAppEvent};

/// Restores and foregrounds the window.
pub fn raise(hwnd: isize) {
    let hwnd = HWND(hwnd as *mut _);
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
    }
}

pub fn install(app: &Entity<MailApp>, hwnd: isize, cx: &mut App) {
    cx.subscribe(app, move |_, event: &MailAppEvent, _| {
        if matches!(event, MailAppEvent::Backend(BackendEvent::FocusWindow | BackendEvent::OpenThread { .. })) {
            raise(hwnd);
        }
    })
    .detach();
}
