//! Printing a conversation. Port of the `thread:print` IPC: the printable document comes from
//! `gn_core::print_document::build_print_document` (script-less CSP baked in), is rendered by a hidden
//! WebView2 on the local profile and handed to its print (`window.print()`, the system print dialog) —
//! the Electron hidden `BrowserWindow`. The document goes through a temp file (a `data:` URL tops out at
//! 2 MB in WebView2); the hidden view and file are kept until the next print or app exit, because wry
//! reports no print-finished callback to tear them down earlier.
//!
//! [`print_thread`] is the entry point for shortcut/menu code; [`install`] also answers
//! `MailAppEvent::PrintThread`.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use gn_core::print_document::build_print_document;
use gpui_kit::*;
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::{PageLoadEvent, Rect, WebViewBuilder};

use super::webview::{NativeParent, Profile, Web};
use crate::app::{MailApp, MailAppEvent};
use crate::i18n::{t_args, translate};

/// How long the hidden view gets to load the document before printing is abandoned.
const LOAD_TIMEOUT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(40);

/// The main window, recorded by [`install`] so [`print_thread`] needs no window argument.
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    /// The hidden print view and its temp file, alive until the next print.
    static PRINT_VIEW: RefCell<Option<(Web, PathBuf)>> = const { RefCell::new(None) };
}

fn file_url(path: &std::path::Path) -> Result<String> {
    url::Url::from_file_path(path).map(String::from).map_err(|()| anyhow::anyhow!("not an absolute path: {}", path.display()))
}

/// Opens the system print dialog for `html` (a complete printable document). Errors (no WebView2
/// runtime, the document failing to load) are reported with a toast on `app`.
pub fn print_thread(app: &Entity<MailApp>, html: String, cx: &mut App) {
    let app = app.clone();
    cx.spawn(async move |cx| {
        if let Err(e) = print(html, cx).await {
            log::error!("print failed: {e:#}");
            app.update(cx, |app, cx| app.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx));
        }
    })
    .detach();
}

async fn print(html: String, cx: &mut AsyncApp) -> Result<()> {
    let hwnd = MAIN_HWND.load(Ordering::Relaxed);
    let parent = std::num::NonZeroIsize::new(hwnd).map(NativeParent::from_hwnd).context("no main window to print from")?;

    let dir = std::env::temp_dir().join("gmail-native");
    std::fs::create_dir_all(&dir).context("creating temp dir")?;
    let path = dir.join(format!("print-{}.html", std::process::id()));
    std::fs::write(&path, html).context("writing the print document")?;

    let loaded = Rc::new(Cell::new(false));
    let mut context = Web::context(Profile::Local);
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(file_url(&path)?)
        // A 1x1 hidden view: it only has to lay the document out.
        .with_bounds(Rect { position: PhysicalPosition::new(0, 0).into(), size: PhysicalSize::new(1u32, 1u32).into() })
        .with_visible(false)
        .with_on_page_load_handler({
            let loaded = loaded.clone();
            move |event, _| {
                if matches!(event, PageLoadEvent::Finished) {
                    loaded.set(true);
                }
            }
        })
        .build_as_child(&parent)
        .context("creating the print view")?;
    let web = Web::new(view, context);

    let mut waited = Duration::ZERO;
    while !loaded.get() {
        if waited >= LOAD_TIMEOUT {
            bail!("the print document did not load");
        }
        cx.background_executor().timer(POLL).await;
        waited += POLL;
    }
    web.view.print().context("opening the print dialog")?;
    // Replacing drops the previous view; its temp file goes with it (unless the path is reused).
    if let Some((_, old)) = PRINT_VIEW.with(|slot| slot.borrow_mut().replace((web, path.clone())))
        && old != path
    {
        std::fs::remove_file(old).ok();
    }
    Ok(())
}

pub fn install(app: &Entity<MailApp>, hwnd: isize, cx: &mut App) {
    MAIN_HWND.store(hwnd, Ordering::Relaxed);
    cx.subscribe(app, |app, event: &MailAppEvent, cx| {
        if let MailAppEvent::PrintThread { thread, messages, .. } = event {
            print_thread(&app, build_print_document(thread, messages, &translate), cx);
        }
    })
    .detach();
}
