//! Gmail Native UI: the GPUI shell (rail, header, sidebar, thread list, reader) over `gn_core::MailBackend`.
//!
//! [`run`] opens the main window with a [`MailApp`] root view built from an `Arc<dyn MailBackend>`.
//! `MailApp`'s module docs list the extension points other parts of the app plug into (search bar,
//! composer windows, settings screen, context menus, move/label/snooze modals, shortcuts, web panes).

mod actions;
pub mod app;
pub mod assets;
pub mod compose;
pub mod html_render;
pub mod i18n;
mod i18n_en;
mod i18n_nl;
pub mod icon_data;
pub mod interactions;
pub mod logic;
pub mod os;
pub mod panes;
pub mod reader;
pub mod settings;
pub mod theme;
pub mod views;

use std::sync::Arc;

use gn_core::MailBackend;
use gpui_kit::*;

pub use app::{MailApp, MailAppEvent};
pub use reader::ReaderView;

/// Minimum window size (design pixels).
pub const MIN_WINDOW_SIZE: (f32, f32) = (900.0, 600.0);

/// Window options for the main window: centred 1280x800, minimum 900x600, titled "Gmail Native".
pub fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1280.0), px(800.0)), cx))),
        window_min_size: Some(size(px(MIN_WINDOW_SIZE.0), px(MIN_WINDOW_SIZE.1))),
        titlebar: Some(TitlebarOptions { title: Some("Gmail Native".into()), ..Default::default() }),
        ..Default::default()
    }
}

/// Installs globals (components, assets are set on the application) and opens the main window.
/// Returns the root entity so the caller can wire the extension points before the first frame.
pub fn open_main_window(backend: Arc<dyn MailBackend>, cx: &mut App) -> anyhow::Result<(AnyWindowHandle, Entity<MailApp>)> {
    let options = window_options(cx);
    gpui_kit::open_window(options, cx, move |window, cx| {
        let app = cx.new(|cx| MailApp::new(backend, window, cx));
        settings::install(&app, window, cx);
        os::install(&app, window, cx);
        interactions::install(&app, window, cx);
        compose::install(&app, window, cx);
        app
    })
}

/// Runs the application until the last window closes. `initial_seed` is the `mailto:` link this
/// process was launched with, if any; it opens a composer once an account is active.
pub fn run(backend: Arc<dyn MailBackend>, initial_seed: Option<gn_core::ComposeSeed>) {
    gpui_kit::application().with_assets(assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let app = match open_main_window(backend, cx) {
            Ok((_, app)) => app,
            Err(e) => {
                log::error!("failed to open the main window: {e:#}");
                cx.quit();
                return;
            }
        };
        if let Some(seed) = initial_seed {
            app.update(cx, |app, cx| app.compose_mailto(seed, cx));
        }
        cx.activate(true);
    });
}
