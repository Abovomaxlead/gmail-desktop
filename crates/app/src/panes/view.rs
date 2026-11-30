//! `WebPane`: one embedded Google pane (Chat/Meet/Calendar) as a wry child webview over the pane slot.
//!
//! The view renders a placeholder `canvas` whose prepaint reports the slot's bounds every frame; the
//! native webview is created lazily on the first such frame and then repositioned to those bounds (so
//! window resizes, sidebar toggles and UI-scale changes all follow) and shown. It is hidden (kept alive)
//! when another pane becomes active. Policy decisions all come from [`super::policy`]; this file is the
//! wry/WebView2 wiring of `initPanes`:
//!
//! * `will-navigate`/`did-navigate` -> the navigation handler (wry reports every hop, redirects
//!   included) feeding a [`NavGuard`]; foreign hosts go to the browser, Meet rooms bounce out, login-wall
//!   markers raise the fallback banner.
//! * `setWindowOpenHandler` -> the new-window handler: accounts.google.com popups open as real WebView2
//!   windows on the same profile (federated sign-in needs `window.opener`); everything else goes to the
//!   browser. The popup is not individually policed or reloaded-on-close (wry cannot hook it): the
//!   sign-in cookies live in the shared profile either way.
//! * `did-fail-load` -> WebView2's `NavigationCompleted` (via `webview2-com`) with the cancelled status
//!   (Electron's `ERR_ABORTED`) ignored, raising the fallback.
//! * `setPermissionRequestHandler` -> the permission handler (camera/mic: Meet only, notifications:
//!   Chat/Mail/Calendar and the DND/quiet-hours gate).
//! * the fallback (`signalFallback`) drops the faulted webview and shows a banner with
//!   "Open in browser"; the next activation (or dismissing the banner) builds a fresh webview.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use gn_core::Pane;
use gn_core::notify_gate::{NotifyGateSettings, notifications_allowed};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED;
use webview2_com::NavigationCompletedEventHandler;
use wry::{NewWindowResponse, PermissionKind, PermissionResponse, WebViewBuilder, WebViewExtWindows};

use super::policy::{self, NavAction, NavGuard, PanePermission};
use crate::i18n::t;
use crate::icon_data as ic;
use crate::os::webview::{NativeParent, Profile, Web, physical_rect};
use crate::theme::{pal, u};
use crate::views::widgets::icon_button;

/// The notification gate the permission handler consults (DND / quiet hours). Written by
/// [`super::install`] from the app settings; read from the webview's permission callback.
static NOTIFY_GATE: Mutex<Option<NotifyGateSettings>> = Mutex::new(None);

pub fn set_notify_gate(settings: NotifyGateSettings) {
    *NOTIFY_GATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(settings);
}

fn notifications_open() -> bool {
    match NOTIFY_GATE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        Some(gate) => notifications_allowed(gate, &chrono::Local::now()),
        None => true,
    }
}

/// The failure banner shown over a pane whose webview was dropped.
#[derive(Debug, Clone)]
struct Fallback {
    url: String,
    /// i18n key of the explanation.
    message: &'static str,
}

/// What a webview callback asks the pane to do once it is back on the main loop (callbacks run in the
/// middle of WebView2 notifications, so they never touch the webview or the entity directly).
#[derive(Debug)]
enum PaneEvent {
    Fallback(Fallback),
    LoadUrl(String),
}

struct PaneState {
    parent: Option<NativeParent>,
    web: Option<Web>,
    creating: bool,
    bounds: Option<Bounds<Pixels>>,
    scale: f32,
    visible: bool,
    fallback: Option<Fallback>,
}

impl PaneState {
    /// Moves the webview to the last reported slot bounds and shows it.
    fn sync(&mut self) {
        let (Some(web), Some(bounds)) = (&self.web, self.bounds) else { return };
        if let Err(e) = web.view.set_bounds(physical_rect(bounds, self.scale)) {
            log::warn!("pane set_bounds failed: {e}");
        }
        if !self.visible {
            self.visible = true;
            web.view.set_visible(true).ok();
            web.view.focus().ok();
        }
    }

    fn hide(&mut self) {
        if let Some(web) = &self.web
            && self.visible
        {
            web.view.set_visible(false).ok();
            web.view.focus_parent().ok();
        }
        self.visible = false;
    }
}

pub struct WebPane {
    pane: Pane,
    state: Rc<RefCell<PaneState>>,
}

impl WebPane {
    pub fn new(pane: Pane) -> Self {
        Self { pane, state: Rc::new(RefCell::new(PaneState { parent: None, web: None, creating: false, bounds: None, scale: 1.0, visible: false, fallback: None })) }
    }

    /// The rail switched to `active`: hide this pane's webview unless it is the active one (which then
    /// shows itself on its next painted frame). Leaving a pane also clears its fallback banner, so the
    /// next visit builds a fresh view (TS: `setPane` re-creating the faulted pane's view).
    pub fn on_pane_changed(&mut self, active: Pane, cx: &mut Context<Self>) {
        if active == self.pane {
            return;
        }
        let mut st = self.state.borrow_mut();
        st.hide();
        if st.fallback.take().is_some() {
            cx.notify();
        }
    }

    fn handle(&mut self, event: PaneEvent, cx: &mut Context<Self>) {
        let mut st = self.state.borrow_mut();
        match event {
            PaneEvent::Fallback(fallback) => {
                // Drop the faulted webview so the banner is visible and the next attempt is fresh.
                st.web = None;
                st.visible = false;
                st.fallback = Some(fallback);
                cx.notify();
            }
            PaneEvent::LoadUrl(url) => {
                if let Some(web) = &st.web {
                    web.view.load_url(&url).ok();
                }
            }
        }
    }

    fn dismiss_fallback(&mut self, cx: &mut Context<Self>) {
        self.state.borrow_mut().fallback = None;
        cx.notify();
    }

    fn banner(&self, fallback: &Fallback, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let url = fallback.url.clone();
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(u(12.0))
            .px(u(16.0))
            .py(u(8.0))
            .text_size(u(13.0))
            .bg(p.surface_raised)
            .text_color(p.text2)
            .border_b_1()
            .border_color(p.hairline)
            .child(div().flex_1().child(t(fallback.message)))
            .child(
                div()
                    .id("pane-open-in-browser")
                    .px(u(8.0))
                    .py(u(4.0))
                    .rounded(u(4.0))
                    .cursor_pointer()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.accent)
                    .child(t("pane.openInBrowser"))
                    .on_click(move |_, _, _| {
                        // Same guard as the TS `shell:openExternal`: only validated Google https URLs.
                        if policy::is_allowed_pane_url(&url) {
                            open::that_detached(&url).ok();
                        }
                    }),
            )
            .child(
                icon_button("pane-dismiss", ic::CLOSE, 24.0, 14.0, p.text2, p)
                    .opacity(0.6)
                    .hover(|s| s.opacity(1.0))
                    .on_click(cx.listener(|this, _, _, cx| this.dismiss_fallback(cx))),
            )
    }
}

impl Render for WebPane {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fallback = self.state.borrow().fallback.clone();
        let (state, weak, pane) = (self.state.clone(), cx.weak_entity(), self.pane);
        let slot = canvas(
            move |bounds, window, cx| {
                {
                    let mut st = state.borrow_mut();
                    st.bounds = Some(bounds);
                    st.scale = window.scale_factor();
                    if st.parent.is_none() {
                        st.parent = NativeParent::of(window);
                    }
                    st.sync();
                    if st.web.is_some() || st.creating || st.fallback.is_some() {
                        return;
                    }
                    st.creating = true;
                }
                let (state, weak) = (state.clone(), weak.clone());
                cx.spawn(async move |cx| create_webview(pane, state, weak, cx).await).detach();
            },
            |_, _, _, _| {},
        )
        .size_full();
        div()
            .relative()
            .size_full()
            .child(slot)
            .when_some(fallback.as_ref(), |d, f| d.child(self.banner(f, cx)))
    }
}

/// Builds the pane's webview on the main loop with no gpui borrow held (building pumps messages).
async fn create_webview(pane: Pane, state: Rc<RefCell<PaneState>>, weak: WeakEntity<WebPane>, cx: &mut AsyncApp) {
    let (parent, bounds, scale) = {
        let st = state.borrow();
        (st.parent, st.bounds, st.scale)
    };
    let (Some(parent), Some(bounds), Some(url)) = (parent, bounds, policy::pane_url(pane)) else {
        state.borrow_mut().creating = false;
        return;
    };
    let emit: Rc<dyn Fn(PaneEvent)> = {
        let (weak, app) = (weak.clone(), cx.clone());
        Rc::new(move |event| {
            let weak = weak.clone();
            app.spawn(async move |cx| {
                weak.update(cx, |this, cx| this.handle(event, cx)).ok();
            })
            .detach();
        })
    };
    let result = build(pane, url, &parent, physical_rect(bounds, scale), emit.clone());
    let mut st = state.borrow_mut();
    st.creating = false;
    match result {
        Ok(web) => {
            st.web = Some(web);
            st.visible = false;
            st.sync();
        }
        Err(e) => {
            log::error!("could not create the {pane:?} webview: {e:#}");
            drop(st);
            emit(PaneEvent::Fallback(Fallback { url: url.to_string(), message: "pane.loadFailed" }));
        }
    }
}

fn build(pane: Pane, url: &'static str, parent: &NativeParent, rect: wry::Rect, emit: Rc<dyn Fn(PaneEvent)>) -> anyhow::Result<Web> {
    let guard = Rc::new(RefCell::new(NavGuard::strict()));
    // Host of the page the webview is on (the permission callback gets no origin from wry).
    let host = Arc::new(Mutex::new(policy::host_of(url)));

    let nav_emit = emit.clone();
    let nav_host = host.clone();
    let navigation = move |target: String| -> bool {
        if target == "about:blank" {
            return true;
        }
        let step = guard.borrow_mut().step(&target, Instant::now());
        match step.action {
            NavAction::External => {
                open_external(&target);
                return false;
            }
            NavAction::Deny => return false,
            NavAction::Allow => {}
        }
        // Joining a Meet room launches the default browser instead of the call running in-pane. `prev` is
        // the state the hop was evaluated in, so a Google host disarming a federated chain is never diverted.
        if policy::should_bounce_meet_external(step.prev, step.action, &target) {
            open_external(&target);
            // In the Meet pane the web app has already flipped to its "joining..." overlay; since the
            // navigation was blocked it would hang there, so send it back to the Meet start screen.
            if pane == Pane::Meet {
                nav_emit(PaneEvent::LoadUrl(url.to_string()));
            }
            return false;
        }
        if policy::is_login_wall(&target) {
            nav_emit(PaneEvent::Fallback(Fallback { url: target.clone(), message: "pane.signinBlocked" }));
        }
        *nav_host.lock().unwrap_or_else(|e| e.into_inner()) = policy::host_of(&target);
        true
    };

    let permission_host = host.clone();
    let permission = move |kind: PermissionKind| -> PermissionResponse {
        let class = match kind {
            PermissionKind::Microphone | PermissionKind::Camera => PanePermission::Media,
            PermissionKind::Notifications => PanePermission::Notifications,
            _ => PanePermission::Other,
        };
        let host = permission_host.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if policy::permission_decision(class, &host, notifications_open()) { PermissionResponse::Allow } else { PermissionResponse::Deny }
    };

    // window.open(): an accounts.google.com sign-in popup is a real window on the same profile; any other
    // target goes to the browser. The popup never spawns pane content of its own.
    let new_window = move |target: String, _features: wry::NewWindowFeatures| -> NewWindowResponse {
        if policy::host_of(&target) == "accounts.google.com" && policy::is_allowed_pane_url(&target) {
            return NewWindowResponse::Allow;
        }
        open_external(&target);
        NewWindowResponse::Deny
    };

    let mut context = Web::context(Profile::Google);
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(url)
        .with_bounds(rect)
        .with_navigation_handler(navigation)
        .with_new_window_req_handler(new_window)
        .with_permission_handler(permission)
        .build_as_child(parent)?;

    // did-fail-load: the cancelled status is Electron's ERR_ABORTED (-3): an ordinary navigation/redirect
    // abort (including the ones our own navigation handler causes), not a failure.
    let fail_emit = emit;
    let completed = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
        let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
        let (mut ok, mut status) = (windows::core::BOOL(1), Default::default());
        unsafe {
            args.IsSuccess(&mut ok)?;
            args.WebErrorStatus(&mut status)?;
        }
        if !ok.as_bool() && status != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
            let mut source = windows::core::PWSTR::null();
            unsafe { sender.Source(&mut source)? };
            let failed = webview2_com::take_pwstr(source);
            let failed = if failed.is_empty() || failed.starts_with("edge:") { url.to_string() } else { failed };
            fail_emit(PaneEvent::Fallback(Fallback { url: failed, message: "pane.loadFailed" }));
        }
        Ok(())
    }));
    let mut token = Default::default();
    unsafe { view.webview().add_NavigationCompleted(&completed, &mut token)? };

    Ok(Web::new(view, context))
}

fn open_external(url: &str) {
    if policy::is_openable_externally(url) {
        open::that_detached(url).ok();
    }
}
