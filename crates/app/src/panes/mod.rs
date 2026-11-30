//! The embedded Google web panes (Chat, Meet, Calendar). Port of `src/main/shell/panes.ts`:
//! [`policy`] holds the pure navigation/permission rules (unit-tested), `view` the wry child webview
//! that fills the pane slot. [`install`] creates one `WebPane` per pane, fills `MailApp::set_pane_slot`,
//! and reacts to `PaneChanged` (hide the webviews of inactive panes) and settings changes (the
//! notification gate the permission handler consults).

pub mod policy;
mod view;

use gn_core::notify_gate::NotifyGateSettings;
use gn_core::{BackendEvent, Pane, StoreScope};
use gpui_kit::*;

use crate::app::{MailApp, MailAppEvent};
use view::WebPane;

const EMBEDDED: [Pane; 3] = [Pane::Chat, Pane::Meet, Pane::Calendar];

pub fn install(app: &Entity<MailApp>, cx: &mut App) {
    view::set_notify_gate(NotifyGateSettings::from(app.read(cx).settings()));
    let panes: Vec<(Pane, Entity<WebPane>)> = EMBEDDED.into_iter().map(|pane| (pane, cx.new(|_| WebPane::new(pane)))).collect();
    for (pane, view) in &panes {
        app.update(cx, |app, cx| app.set_pane_slot(*pane, Some(view.clone().into()), cx));
    }
    cx.subscribe(app, move |app, event: &MailAppEvent, cx| match event {
        MailAppEvent::PaneChanged(active) => {
            view::set_notify_gate(NotifyGateSettings::from(app.read(cx).settings()));
            for (_, view) in &panes {
                view.update(cx, |view, cx| view.on_pane_changed(*active, cx));
            }
        }
        MailAppEvent::Backend(BackendEvent::StoreChanged(e)) if e.scope == StoreScope::Settings => {
            // The shell reloads its settings asynchronously after this event; read them once it has.
            let app = app.clone();
            cx.spawn(async move |cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
                app.read_with(cx, |app, _| view::set_notify_gate(NotifyGateSettings::from(app.settings())));
            })
            .detach();
        }
        _ => {}
    })
    .detach();
}
