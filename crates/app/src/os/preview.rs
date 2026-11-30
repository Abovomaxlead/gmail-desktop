//! Full-window attachment preview. Port of `AttachmentPreview.tsx`: a dimmed modal with a title bar
//! (filename + size, Download, Close) over a body that shows
//!
//! * images natively (`img`, contain-fit),
//! * text natively (first 1 MB, UTF-8, wrapped monospace on white, with a truncation note),
//! * PDF / audio / video in a wry webview (WebView2's own viewer/player) over the body area, loading the
//!   bytes from a temp file (the Blob URL of the original),
//! * a file card for types without a preview, and a "Preview" button instead of auto-fetching above
//!   20 MB; failures offer Retry.
//!
//! Text previews are rendered from the decoded bytes only and never loaded as a document: an HTML
//! attachment is shown as source, not executed. The webview kinds (PDF/audio/video) get no HTML either:
//! the temp file has the attachment's media type by extension and the view is locked to it (navigation
//! elsewhere is refused, no popups).
//!
//! Escape closes the overlay (and [`is_open`] lets other key handlers stand down while it is up, as the
//! original owns Escape exclusively). `MailAppEvent::PreviewAttachment` opens it; [`install`] adds the
//! overlay to the shell.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gn_core::format_size::format_size;
use gn_core::preview_kind::{PreviewKind, preview_kind};
use gn_core::{AttachmentMeta, MailBackend};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use wry::{NewWindowResponse, WebViewBuilder};

use super::webview::{NativeParent, Profile, Web, physical_rect};
use crate::app::{MailApp, MailAppEvent};
use crate::html_render::render::image_from_bytes;
use crate::i18n::{t, t_args, translate};
use crate::icon_data as ic;
use crate::reader::download_dir;
use crate::theme::{Palette, pal, u};
use crate::views::widgets::{icon, icon_button, spinner};

/// Above this size the overlay does not auto-fetch; the user gets an explicit Preview button.
pub const SIZE_GUARD_BYTES: u64 = 20 * 1024 * 1024;
/// Text previews render at most this many bytes, with a truncation note.
pub const TEXT_PREVIEW_BYTES: usize = 1024 * 1024;

static OPEN: AtomicBool = AtomicBool::new(false);

/// Whether a preview overlay is currently showing (it owns Escape while it is).
pub fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// Previewable files under the size guard fetch immediately; large ones wait for the Preview click.
pub fn wants_fetch(kind: Option<PreviewKind>, size_bytes: u64) -> bool {
    kind.is_some() && size_bytes <= SIZE_GUARD_BYTES
}

/// The text shown for a text attachment: at most [`TEXT_PREVIEW_BYTES`], decoded as UTF-8 (lossily),
/// plus whether it was cut.
pub fn text_preview(bytes: &[u8]) -> (String, bool) {
    let truncated = bytes.len() > TEXT_PREVIEW_BYTES;
    let slice = if truncated { &bytes[..TEXT_PREVIEW_BYTES] } else { bytes };
    (String::from_utf8_lossy(slice).into_owned(), truncated)
}

/// File extension for the temp file a webview kind is loaded from (the viewer picks the handler by it).
fn temp_extension(kind: PreviewKind, filename: &str) -> String {
    let own = filename
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .filter(|ext| !ext.is_empty() && ext.len() <= 5 && ext.bytes().all(|b| b.is_ascii_alphanumeric()));
    match (kind, own) {
        (PreviewKind::Pdf, _) => "pdf".into(),
        (_, Some(ext)) => ext,
        (PreviewKind::Audio, None) => "mp3".into(),
        (PreviewKind::Video, None) => "mp4".into(),
        (_, None) => "bin".into(),
    }
}

/// What the background decode produced (`ListState` is not `Send`, so it is added on the main thread).
enum Built {
    Image(Arc<Image>),
    Text { lines: Arc<Vec<SharedString>>, truncated: bool },
    Web(PathBuf),
    Undecodable,
}

/// What a fetched attachment turned into.
enum Ready {
    Image(Arc<Image>),
    Text { lines: Arc<Vec<SharedString>>, truncated: bool, list: ListState },
    /// PDF/audio/video: the temp file the webview loads.
    Web(PathBuf),
    /// The bytes did not decode as the kind they claim.
    Undecodable,
}

enum Fetch {
    Idle,
    Loading,
    Error,
    Ready { ready: Ready, bytes: Arc<Vec<u8>> },
}

struct Open {
    account_id: i64,
    message_id: String,
    attachment: AttachmentMeta,
    kind: Option<PreviewKind>,
    wanted: bool,
    fetch: Fetch,
    /// Bumped by every fetch and by close, so a late result for an old state is dropped.
    generation: u64,
}

/// The native webview under the body area (PDF/audio/video).
#[derive(Default)]
struct WebSlot {
    parent: Option<NativeParent>,
    bounds: Option<Bounds<Pixels>>,
    scale: f32,
    web: Option<Web>,
    creating: bool,
}

impl WebSlot {
    fn sync(&self) {
        if let (Some(web), Some(bounds)) = (&self.web, self.bounds) {
            web.view.set_bounds(physical_rect(bounds, self.scale)).ok();
        }
    }
}

pub struct AttachmentPreview {
    app: WeakEntity<MailApp>,
    backend: Arc<dyn MailBackend>,
    open: Option<Open>,
    slot: Rc<RefCell<WebSlot>>,
    generation: u64,
}

impl AttachmentPreview {
    pub fn new(app: WeakEntity<MailApp>, backend: Arc<dyn MailBackend>) -> Self {
        Self { app, backend, open: None, slot: Rc::default(), generation: 0 }
    }

    pub fn open_preview(&mut self, account_id: i64, message_id: String, attachment: AttachmentMeta, cx: &mut Context<Self>) {
        self.discard();
        let kind = preview_kind(&attachment.mime_type, &attachment.filename);
        let wanted = wants_fetch(kind, attachment.size_bytes);
        self.generation += 1;
        self.open = Some(Open { account_id, message_id, attachment, kind, wanted, fetch: Fetch::Idle, generation: self.generation });
        OPEN.store(true, Ordering::Relaxed);
        if wanted {
            self.fetch(cx);
        }
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.discard();
        OPEN.store(false, Ordering::Relaxed);
        cx.notify();
    }

    /// Tears down the current preview: the webview first, then its temp file.
    fn discard(&mut self) {
        self.generation += 1;
        self.slot = Rc::default();
        if let Some(Open { fetch: Fetch::Ready { ready: Ready::Web(path), .. }, .. }) = self.open.take() {
            // The webview (dropped with the old slot) may still hold the file for a moment; a failed
            // delete is retried by the OS temp cleaning, so ignore it.
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(500));
                std::fs::remove_file(path).ok();
            });
        }
    }

    fn fetch(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else { return };
        self.generation += 1;
        open.generation = self.generation;
        open.fetch = Fetch::Loading;
        let (generation, kind, backend) = (open.generation, open.kind, self.backend.clone());
        let (account_id, message_id, attachment) = (open.account_id, open.message_id.clone(), open.attachment.clone());
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let bytes = Arc::new(backend.get_attachment(account_id, &message_id, &attachment.attachment_id)?);
                    let built = build(kind, &attachment, &bytes)?;
                    anyhow::Ok((built, bytes))
                })
                .await;
            this.update(cx, |this, cx| {
                let Some(open) = &mut this.open else { return };
                if open.generation != generation {
                    return;
                }
                open.fetch = match result {
                    Ok((built, bytes)) => Fetch::Ready { ready: built.into_ready(), bytes },
                    Err(e) => {
                        log::warn!("attachment preview failed: {e:#}");
                        Fetch::Error
                    }
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Saves the attachment, reusing the fetched bytes when there are some.
    fn download(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &self.open else { return };
        let rx = cx.prompt_for_new_path(&download_dir(), Some(&open.attachment.filename));
        let cached = match &open.fetch {
            Fetch::Ready { bytes, .. } => Some(bytes.clone()),
            _ => None,
        };
        let (backend, account_id, message_id, attachment) = (self.backend.clone(), open.account_id, open.message_id.clone(), open.attachment.clone());
        let app = self.app.clone();
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = rx.await else { return };
            let result = cx
                .background_spawn(async move {
                    let bytes = match cached {
                        Some(bytes) => bytes,
                        None => Arc::new(backend.get_attachment(account_id, &message_id, &attachment.attachment_id)?),
                    };
                    std::fs::write(&path, bytes.as_slice())?;
                    anyhow::Ok(path)
                })
                .await;
            app.update(cx, |app, cx| match result {
                Ok(path) => app.toast(t_args("reader.saved", &[("path", &path.display().to_string())]), cx),
                Err(e) => app.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx),
            })
            .ok();
        })
        .detach();
    }

    fn file_card(&self, open: &Open, message: String, with_preview_button: bool, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let size = format_size(open.attachment.size_bytes, &translate);
        div()
            .max_w(u(448.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(u(12.0))
            .rounded(u(16.0))
            .bg(p.surface)
            .px(u(40.0))
            .py(u(32.0))
            .text_center()
            .child(
                div()
                    .size(u(56.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(u(12.0))
                    .bg(rgb(0xe8f0fe))
                    .child(icon(ic::FILE, 28.0).text_color(rgb(0x0b57d0))),
            )
            .child(div().max_w_full().truncate().text_size(u(14.0)).text_color(p.text1).child(open.attachment.filename.clone()))
            .child(div().text_size(u(12.0)).text_color(p.text3).child(size))
            .child(div().text_size(u(13.0)).text_color(p.text2).child(message))
            .child(
                div()
                    .mt(u(8.0))
                    .flex()
                    .flex_row()
                    .gap(u(12.0))
                    .when(with_preview_button, |d| {
                        d.child(
                            div()
                                .id("preview-anyway")
                                .px(u(22.0))
                                .py(u(9.0))
                                .rounded(u(18.0))
                                .border_1()
                                .border_color(p.hairline_strong)
                                .text_size(u(14.0))
                                .text_color(p.text1)
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.accent_soft))
                                .child(t("preview.previewAnyway"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(open) = &mut this.open {
                                        open.wanted = true;
                                    }
                                    this.fetch(cx);
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        div()
                            .id("preview-card-download")
                            .px(u(22.0))
                            .py(u(9.0))
                            .rounded(u(18.0))
                            .bg(p.accent)
                            .text_size(u(14.0))
                            .text_color(p.on_accent)
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.9))
                            .child(t("preview.download"))
                            .on_click(cx.listener(|this, _, _, cx| this.download(cx))),
                    ),
            )
            .into_any_element()
    }

    fn body(&self, open: &Open, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let on_dark = hsla(0.0, 0.0, 1.0, 0.9);
        let filename = open.attachment.filename.clone();
        match &open.fetch {
            Fetch::Ready { ready: Ready::Image(image), .. } => img(image.clone()).size_full().object_fit(ObjectFit::ScaleDown).into_any_element(),
            Fetch::Ready { ready: Ready::Text { lines, truncated, list: state }, .. } => {
                let lines = lines.clone();
                div()
                    .size_full()
                    .max_w(u(896.0))
                    .flex()
                    .flex_col()
                    .gap(u(8.0))
                    .when(*truncated, |d| d.child(div().text_center().text_size(u(12.0)).text_color(hsla(0.0, 0.0, 1.0, 0.8)).child(t("preview.truncated"))))
                    .child(
                        div().flex_1().min_h_0().rounded(u(8.0)).bg(rgb(0xffffff)).p(u(16.0)).font_family("Consolas").text_size(u(12.0)).line_height(relative(1.6)).text_color(rgb(0x202124)).child(
                            list(state.clone(), move |ix, _, _| {
                                let line = lines.get(ix).cloned().unwrap_or_default();
                                // An empty line still takes its row height.
                                div().whitespace_normal().child(if line.is_empty() { SharedString::from(" ") } else { line }).into_any_element()
                            })
                            .size_full(),
                        ),
                    )
                    .into_any_element()
            }
            Fetch::Ready { ready: Ready::Web(path), .. } => {
                let (slot, url) = (self.slot.clone(), path.clone());
                canvas(
                    move |bounds, window, cx| {
                        let mut st = slot.borrow_mut();
                        st.bounds = Some(bounds);
                        st.scale = window.scale_factor();
                        if st.parent.is_none() {
                            st.parent = NativeParent::of(window);
                        }
                        st.sync();
                        if st.web.is_some() || st.creating {
                            return;
                        }
                        st.creating = true;
                        drop(st);
                        let (slot, url) = (slot.clone(), url.clone());
                        cx.spawn(async move |_| create_web(slot, url)).detach();
                    },
                    |_, _, _, _| {},
                )
                .size_full()
                .into_any_element()
            }
            Fetch::Ready { ready: Ready::Undecodable, .. } => self.file_card(open, t("preview.none"), false, p, cx),
            Fetch::Loading => self.loading(&filename, on_dark),
            Fetch::Idle if open.wanted => self.loading(&filename, on_dark),
            Fetch::Error => div()
                .flex()
                .flex_col()
                .items_center()
                .gap(u(12.0))
                .text_color(on_dark)
                .child(div().text_size(u(13.0)).child(t("preview.error")))
                .child(
                    div()
                        .id("preview-retry")
                        .px(u(22.0))
                        .py(u(9.0))
                        .rounded(u(18.0))
                        .border_1()
                        .border_color(hsla(0.0, 0.0, 1.0, 0.4))
                        .text_size(u(14.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(hsla(0.0, 0.0, 1.0, 0.1)))
                        .child(t("preview.retry"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.fetch(cx);
                            cx.notify();
                        })),
                )
                .into_any_element(),
            Fetch::Idle if open.kind.is_none() => self.file_card(open, t("preview.none"), false, p, cx),
            Fetch::Idle => {
                let size = format_size(open.attachment.size_bytes, &translate);
                self.file_card(open, t_args("preview.tooLarge", &[("size", &size)]), true, p, cx)
            }
        }
    }

    fn loading(&self, filename: &str, color: Hsla) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(u(12.0))
            .text_color(color)
            .child(spinner("preview-spinner", 32.0, color))
            .child(div().text_size(u(13.0)).child(t_args("preview.loading", &[("filename", filename)])))
            .into_any_element()
    }
}

impl Built {
    fn into_ready(self) -> Ready {
        match self {
            Built::Image(image) => Ready::Image(image),
            Built::Text { lines, truncated } => {
                let list = ListState::new(lines.len(), ListAlignment::Top, px(400.0));
                Ready::Text { lines, truncated, list }
            }
            Built::Web(path) => Ready::Web(path),
            Built::Undecodable => Ready::Undecodable,
        }
    }
}

/// Decodes the fetched bytes for `kind` (runs on the background executor).
fn build(kind: Option<PreviewKind>, attachment: &AttachmentMeta, bytes: &Arc<Vec<u8>>) -> anyhow::Result<Built> {
    Ok(match kind {
        None => Built::Undecodable,
        Some(PreviewKind::Image) => image_from_bytes(bytes.to_vec()).map_or(Built::Undecodable, Built::Image),
        Some(PreviewKind::Text) => {
            let (text, truncated) = text_preview(bytes);
            let lines: Vec<SharedString> = text.lines().map(|l| SharedString::from(l.to_string())).collect();
            Built::Text { lines: Arc::new(lines), truncated }
        }
        Some(kind @ (PreviewKind::Pdf | PreviewKind::Audio | PreviewKind::Video)) => {
            // Under the app's own temp dir; unique per fetch so two previews never share a file.
            static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let dir = std::env::temp_dir().join("gmail-native").join("preview");
            std::fs::create_dir_all(&dir)?;
            let name = format!("{}-{}.{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed), temp_extension(kind, &attachment.filename));
            let path = dir.join(name);
            std::fs::write(&path, bytes.as_slice())?;
            Built::Web(path)
        }
    })
}

/// Builds the preview webview with no gpui borrow held (building pumps messages).
fn create_web(slot: Rc<RefCell<WebSlot>>, path: PathBuf) {
    let (parent, bounds, scale) = {
        let st = slot.borrow();
        (st.parent, st.bounds, st.scale)
    };
    let (Some(parent), Some(bounds)) = (parent, bounds) else {
        slot.borrow_mut().creating = false;
        return;
    };
    let Ok(url) = url::Url::from_file_path(&path).map(String::from) else {
        slot.borrow_mut().creating = false;
        return;
    };
    let mut context = Web::context(Profile::Local);
    let allowed = url.clone();
    let result = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(url)
        .with_bounds(physical_rect(bounds, scale))
        .with_focused(false)
        // The view is the file it was opened on: nothing else loads, nothing pops up.
        .with_navigation_handler(move |target| target == allowed || target == "about:blank" || target.starts_with("edge:"))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .build_as_child(&parent);
    let mut st = slot.borrow_mut();
    st.creating = false;
    match result {
        Ok(view) => {
            st.web = Some(Web::new(view, context));
            st.sync();
        }
        Err(e) => log::error!("could not create the preview webview: {e:#}"),
    }
}

impl Render for AttachmentPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(open) = &self.open else { return div().into_any_element() };
        let p = pal(cx);
        let size = format_size(open.attachment.size_bytes, &translate);
        let title = t_args("preview.title", &[("filename", &open.attachment.filename), ("size", &size)]);
        let white = hsla(0.0, 0.0, 1.0, 1.0);
        let body = self.body(open, p, cx);
        div()
            .id("attachment-preview")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .flex()
            .flex_col()
            .bg(hsla(0.0, 0.0, 0.0, 0.8))
            .text_color(white)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(12.0))
                    .px(u(16.0))
                    .py(u(12.0))
                    .child(div().min_w_0().flex_1().truncate().text_size(u(14.0)).child(title))
                    .child(
                        div()
                            .id("preview-download")
                            .flex_none()
                            .px(u(16.0))
                            .py(u(6.0))
                            .rounded_full()
                            .border_1()
                            .border_color(hsla(0.0, 0.0, 1.0, 0.4))
                            .text_size(u(13.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(hsla(0.0, 0.0, 1.0, 0.1)))
                            .child(t("preview.download"))
                            .on_click(cx.listener(|this, _, _, cx| this.download(cx))),
                    )
                    .child(
                        icon_button("preview-close", ic::CLOSE, 36.0, 18.0, white, p)
                            .hover(|s| s.bg(hsla(0.0, 0.0, 1.0, 0.1)))
                            .tooltip(crate::views::widgets::tooltip(t("preview.close")))
                            .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                    ),
            )
            .child(div().flex_1().min_h_0().flex().items_center().justify_center().p(u(24.0)).child(body))
            .into_any_element()
    }
}

/// Adds the preview overlay to the shell, opens it on `MailAppEvent::PreviewAttachment`, and lets
/// Escape close it.
pub fn install(app: &Entity<MailApp>, cx: &mut App) {
    let (weak, backend) = (app.downgrade(), app.read(cx).backend().clone());
    let preview = cx.new(|_| AttachmentPreview::new(weak, backend));
    app.update(cx, |app, cx| app.add_overlay(preview.clone().into(), cx));
    cx.subscribe(app, {
        let preview = preview.clone();
        move |_, event: &MailAppEvent, cx| {
            if let MailAppEvent::PreviewAttachment { account_id, message_id, attachment } = event {
                preview.update(cx, |p, cx| p.open_preview(*account_id, message_id.clone(), attachment.clone(), cx));
            }
        }
    })
    .detach();
    // Keystrokes reach the overlay even while a text input holds focus; once consumed here they stop.
    cx.intercept_keystrokes(move |event, _, cx| {
        if is_open() && event.keystroke.key == "escape" {
            preview.update(cx, |p, cx| p.close(cx));
            cx.stop_propagation();
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;
    use PreviewKind::*;

    #[test]
    fn large_or_unsupported_files_wait_for_a_click() {
        assert!(wants_fetch(Some(Image), 1024));
        assert!(wants_fetch(Some(Pdf), SIZE_GUARD_BYTES));
        assert!(!wants_fetch(Some(Pdf), SIZE_GUARD_BYTES + 1));
        assert!(!wants_fetch(None, 10));
    }

    #[test]
    fn text_is_truncated_at_one_megabyte() {
        let small = b"hello\nworld";
        assert_eq!(text_preview(small), ("hello\nworld".to_string(), false));
        let big = vec![b'a'; TEXT_PREVIEW_BYTES + 10];
        let (text, truncated) = text_preview(&big);
        assert!(truncated);
        assert_eq!(text.len(), TEXT_PREVIEW_BYTES);
    }

    #[test]
    fn invalid_utf8_is_replaced_not_fatal() {
        let (text, _) = text_preview(&[b'o', b'k', 0xff, b'!']);
        assert_eq!(text, "ok\u{fffd}!");
    }

    #[test]
    fn temp_extension_is_safe_and_typed() {
        assert_eq!(temp_extension(Pdf, "weird.exe"), "pdf");
        assert_eq!(temp_extension(Audio, "voice.M4A"), "m4a");
        assert_eq!(temp_extension(Video, "clip"), "mp4");
        assert_eq!(temp_extension(Audio, "x.../..\\y"), "mp3");
        assert_eq!(temp_extension(Video, "a.toolongext"), "mp4");
    }
}
