//! The overlay contract shared by every menu and modal this module shows: a view that renders its own
//! scrim (or transparent click-catcher), emits [`OverlayEvent`]s, and optionally consumes keystrokes
//! (the host forwards them from the app-level keystroke interceptor, so arrow/enter/escape work even
//! while a text input holds focus).

use gpui_kit::*;

/// What an overlay tells the host.
pub enum OverlayEvent<T> {
    /// Close me without a result (scrim click, Escape, cancel button).
    Dismiss,
    /// Close me with a result for the host to act on.
    Done(T),
}

pub trait Overlay: Render + Sized + 'static {
    /// Handle a keystroke; return `true` to consume it (it then never reaches a focused input).
    fn on_key(&mut self, _keystroke: &Keystroke, _window: &mut Window, _cx: &mut Context<Self>) -> bool {
        false
    }
}
