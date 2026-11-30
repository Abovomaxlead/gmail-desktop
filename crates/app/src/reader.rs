//! The reading pane: `ReaderView` (thread header, folder chip, labels menu, messages, inline-composer
//! slot) and one `MessageView` per message (sender avatar, date, to/cc details, quoted-text collapse,
//! native HTML body, inline images, attachment chips with save-to-disk, reply/forward buttons).
//! Ported from `ThreadReader.tsx`; the sandboxed iframe is replaced by [`crate::html_render`].

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gn_core::address::{display_name, email_of};
use gn_core::settings::{AttachmentsPosition, Settings, reader_max_width};
use gn_core::view::View;
use gn_core::{AttachmentMeta, LabelRow, LabelType, MailBackend, MessageRow, OpenedThread, ThreadRow};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::MailApp;
use crate::html_render::render::{ImageSlot, RenderEnv, decode_data_uri, image_from_bytes, render_document};
use crate::html_render::{Document, ImageSrc, parse_html, parse_text, temp_file};
use crate::i18n::{t, t_args};
use crate::icon_data as ic;
use gn_core::attachment_label::attachment_label;
use gn_core::folder_chip::{FolderChipKind, folder_chip_for};
use gn_core::format_size::format_size;
use gn_core::hash_color::hash_color;
use gn_core::loading_state::{LoadState, Placeholder, load_placeholder};
use gn_core::quoted_text::{split_quoted_html, split_quoted_text};

use crate::logic::{hex_u32, initial_of, long_date};
use crate::theme::{Palette, pal, u};
use crate::views::widgets::{icon, icon_button, loading_block, menu_surface, pill_button, spinner, tooltip};

/// Delay before the "opening conversation" pill/spinner appears.
const SPINNER_DELAY_MS: u64 = 180;

/// Finds the attachment a `cid:` reference points at. Gmail's `AttachmentMeta` carries no Content-ID, so
/// match the cid's stem (`logo.png@01D...` gives `logo.png`) against attachment file names.
pub fn match_cid<'a>(cid: &str, attachments: &'a [AttachmentMeta]) -> Option<&'a AttachmentMeta> {
    let stem = cid.split('@').next().unwrap_or(cid).trim().trim_matches(['<', '>']).to_lowercase();
    if stem.is_empty() {
        return None;
    }
    attachments.iter().find(|a| a.filename.to_lowercase() == stem).or_else(|| {
        attachments.iter().find(|a| {
            let name = a.filename.to_lowercase();
            name.rsplit_once('.').is_some_and(|(base, _)| base == stem)
        })
    })
}

pub(crate) fn download_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|h| PathBuf::from(h).join("Downloads"))
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir)
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

// ================================================================================================
// ReaderView
// ================================================================================================

pub struct ReaderView {
    backend: Arc<dyn MailBackend>,
    app: WeakEntity<MailApp>,
    account_id: i64,
    opened: Option<OpenedThread>,
    messages: Vec<Entity<MessageView>>,
    view: View,
    labels: Vec<LabelRow>,
    settings: Settings,
    loading: bool,
    spinner_ready: bool,
    labels_open: bool,
    inline_composer: Option<AnyView>,
    scroll: ScrollHandle,
}

impl ReaderView {
    pub fn new(backend: Arc<dyn MailBackend>, app: WeakEntity<MailApp>, _cx: &mut Context<Self>) -> Self {
        Self {
            backend,
            app,
            account_id: -1,
            opened: None,
            messages: Vec::new(),
            view: View::Inbox,
            labels: Vec::new(),
            settings: Settings::default(),
            loading: false,
            spinner_ready: false,
            labels_open: false,
            inline_composer: None,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn thread(&self) -> Option<&ThreadRow> {
        self.opened.as_ref().map(|o| &o.thread)
    }

    pub fn thread_labels(&self, thread_id: &str) -> Option<Vec<String>> {
        self.thread().filter(|t| t.id == thread_id).map(|t| t.label_ids.clone())
    }

    /// A thread open is in flight: shows a pill over the current thread, or a spinner when empty.
    pub fn set_loading(&mut self, loading: bool, cx: &mut Context<Self>) {
        if loading == self.loading {
            return;
        }
        self.loading = loading;
        self.spinner_ready = false;
        if loading {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(SPINNER_DELAY_MS)).await;
                this.update(cx, |this, cx| {
                    if this.loading {
                        this.spinner_ready = true;
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    pub fn set_thread(&mut self, account_id: i64, opened: OpenedThread, view: View, labels: Vec<LabelRow>, settings: Settings, cx: &mut Context<Self>) {
        self.account_id = account_id;
        self.view = view;
        self.labels = labels;
        self.settings = settings;
        self.labels_open = false;
        self.messages = opened
            .messages
            .iter()
            .map(|m| {
                let (backend, app) = (self.backend.clone(), self.app.clone());
                let (auto, pos) = (self.settings.auto_load_images, self.settings.attachments_position);
                cx.new(|cx| MessageView::new(backend, app, account_id, m.clone(), auto, pos, cx))
            })
            .collect();
        self.opened = Some(opened);
        self.scroll.set_offset(point(px(0.0), px(0.0)));
        self.sync_messages(cx);
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.opened = None;
        self.messages.clear();
        self.loading = false;
        self.labels_open = false;
        cx.notify();
    }

    /// Updates what the reader depends on besides the thread (view for the folder chip, labels, settings).
    pub fn set_context(&mut self, view: View, labels: Vec<LabelRow>, settings: Settings, cx: &mut Context<Self>) {
        self.view = view;
        self.labels = labels;
        self.settings = settings;
        self.sync_messages(cx);
        cx.notify();
    }

    pub fn patch_thread(&mut self, thread_id: &str, patch: &dyn Fn(&mut ThreadRow), cx: &mut Context<Self>) {
        if let Some(o) = self.opened.as_mut().filter(|o| o.thread.id == thread_id) {
            patch(&mut o.thread);
            self.sync_messages(cx);
            cx.notify();
        }
    }

    pub fn replace_thread(&mut self, thread: ThreadRow, cx: &mut Context<Self>) {
        if let Some(o) = self.opened.as_mut().filter(|o| o.thread.id == thread.id) {
            o.thread = thread;
            self.sync_messages(cx);
            cx.notify();
        }
    }

    pub fn set_inline_composer(&mut self, view: Option<AnyView>, cx: &mut Context<Self>) {
        self.inline_composer = view;
        cx.notify();
    }

    fn sync_messages(&mut self, cx: &mut Context<Self>) {
        let starred = self.thread().is_some_and(|t| t.label_ids.iter().any(|l| l == "STARRED"));
        let (auto, pos) = (self.settings.auto_load_images, self.settings.attachments_position);
        for m in &self.messages {
            m.update(cx, |m, cx| m.sync(starred, auto, pos, cx));
        }
    }

    fn with_app(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut MailApp, &mut Context<MailApp>)) {
        self.app.update(cx, f).ok();
    }

    fn render_labels_menu(&self, thread: &ThreadRow, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let users: Vec<&LabelRow> = self.labels.iter().filter(|l| l.kind == LabelType::User).collect();
        let empty = users.is_empty();
        menu_surface(p)
            .absolute()
            .top(u(40.0))
            .right_0()
            .min_w(u(180.0))
            .p(u(8.0))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.labels_open = false;
                cx.notify();
            }))
            .when(empty, |d| d.child(div().px(u(8.0)).py(u(4.0)).text_size(u(13.0)).text_color(p.text2).child(t("reader.noLabels"))))
            .children(users.into_iter().map(|l| {
                let has = thread.label_ids.contains(&l.id);
                let (lid, tid) = (l.id.clone(), thread.id.clone());
                div()
                    .id(SharedString::from(format!("label-{}", l.id)))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(8.0))
                    .px(u(8.0))
                    .py(u(6.0))
                    .rounded(u(6.0))
                    .cursor_pointer()
                    .text_size(u(13.0))
                    .text_color(p.text1)
                    .hover(move |s| s.bg(p.surface_raised))
                    .child(crate::views::widgets::checkbox(
                        if has { crate::views::widgets::CheckState::Checked } else { crate::views::widgets::CheckState::Unchecked },
                        p,
                    ))
                    .child(l.name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let (add, remove) = if has { (vec![], vec![lid.clone()]) } else { (vec![lid.clone()], vec![]) };
                        let tid = tid.clone();
                        this.with_app(cx, move |app, cx| app.set_thread_labels(&tid, add, remove, cx));
                    }))
            }))
    }

    fn empty_reader(&self, p: Palette) -> AnyElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(u(16.0))
            .text_color(p.text3.opacity(0.7))
            .child(icon(ic::EMPTY_MAIL, 64.0).text_color(p.text3.opacity(0.7)))
            .child(div().text_size(u(15.0)).text_color(p.text3).child(t("reader.empty")))
            .into_any_element()
    }
}

impl Render for ReaderView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let shell = div().id("reader").flex_1().min_w_0().h_full().bg(p.surface).flex().flex_col();
        let Some(opened) = self.opened.as_ref() else {
            let body = match load_placeholder(LoadState { has_content: false, loading: self.loading, spinner_ready: self.spinner_ready }) {
                Placeholder::Spinner => div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(loading_block("reader-spin", t("loading.thread"), p))
                    .into_any_element(),
                Placeholder::Empty => self.empty_reader(p),
                _ => div().into_any_element(),
            };
            return shell.child(body);
        };
        let thread = opened.thread.clone();
        let chip = folder_chip_for(&self.view, &thread, &self.labels);
        let chip_label = chip.label.resolve(&crate::i18n::translate);
        let max_width = reader_max_width(self.settings.reader_width);
        let thread_id = thread.id.clone();

        let chip_el = div()
            .mt(u(12.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(u(6.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(6.0))
                    .px(u(8.0))
                    .py(u(3.0))
                    .rounded(u(4.0))
                    .bg(p.hairline)
                    .text_size(u(12.0))
                    .text_color(p.text2)
                    .child(chip_label.clone())
                    .when(chip.kind != FolderChipKind::None, |d| {
                        let kind = chip.kind.clone();
                        let tid = thread_id.clone();
                        d.child(
                            div()
                                .id("chip-remove")
                                .cursor_pointer()
                                .child(icon(ic::CLOSE, 14.0).text_color(p.text2))
                                .tooltip(tooltip(t_args("reader.removeChip", &[("label", &chip_label)])))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let tid = tid.clone();
                                    match kind.clone() {
                                        FolderChipKind::Inbox => this.with_app(cx, move |app, cx| app.archive_thread(&tid, cx)),
                                        FolderChipKind::Label { label_id: l } => {
                                            this.with_app(cx, move |app, cx| app.set_thread_labels(&tid, vec![], vec![l], cx))
                                        }
                                        FolderChipKind::None => {}
                                    }
                                })),
                        )
                    }),
            )
            .child(div().flex_1())
            .child(
                div()
                    .relative()
                    .child(
                        icon_button("labels-btn", ic::TAG, 36.0, 18.0, p.text2, p)
                            .tooltip(tooltip(t("reader.labels")))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.labels_open = !this.labels_open;
                                cx.notify();
                            })),
                    )
                    .when(self.labels_open, |d| d.child(deferred(self.render_labels_menu(&thread, p, cx)).with_priority(2))),
            );

        let content = div()
            .flex()
            .flex_col()
            .px(u(24.0))
            .pt(u(16.0))
            .pb(u(40.0))
            .w_full()
            .when_some(max_width, |d, w| d.max_w(u(w)).mx_auto())
            .child(
                div()
                    .mb(u(18.0))
                    .child(div().text_size(u(22.0)).text_color(p.text1).child(if thread.subject.is_empty() {
                        t("common.noSubject")
                    } else {
                        thread.subject.clone()
                    }))
                    .child(chip_el),
            )
            .children(self.messages.iter().cloned())
            .when_some(self.inline_composer.clone(), |d, c| d.child(div().mt(u(16.0)).child(c)));

        shell
            .child(
                div()
                    .id("reader-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(content),
            )
            .when(self.loading && self.spinner_ready, |d| {
                // Opening another thread keeps this one on screen: a floating pill marks the wait.
                d.child(
                    div().absolute().top(u(8.0)).left_0().right_0().flex().justify_center().child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(u(8.0))
                            .px(u(12.0))
                            .py(u(6.0))
                            .rounded_full()
                            .border_1()
                            .border_color(p.hairline_strong)
                            .bg(p.surface)
                            .text_size(u(12.0))
                            .text_color(p.text2)
                            .shadow_sm()
                            .child(spinner("reader-pill-spin", 12.0, p.text2))
                            .child(t("loading.thread")),
                    ),
                )
            })
    }
}

// ================================================================================================
// MessageView
// ================================================================================================

pub struct MessageView {
    backend: Arc<dyn MailBackend>,
    app: WeakEntity<MailApp>,
    account_id: i64,
    msg: MessageRow,
    sender_email: String,
    sender_name: String,
    full: Document,
    visible: Document,
    has_quote: bool,
    show_quoted: bool,
    details_open: bool,
    more_open: bool,
    images: HashMap<String, ImageSlot>,
    images_allowed: bool,
    has_remote_images: bool,
    auto_load: bool,
    attachments_position: AttachmentsPosition,
    starred: bool,
}

impl MessageView {
    #[allow(clippy::too_many_arguments)]
    fn new(
        backend: Arc<dyn MailBackend>,
        app: WeakEntity<MailApp>,
        account_id: i64,
        msg: MessageRow,
        auto_load: bool,
        attachments_position: AttachmentsPosition,
        cx: &mut Context<Self>,
    ) -> Self {
        let (full, visible, has_quote) = match &msg.body_html {
            Some(html) => {
                let split = split_quoted_html(html);
                let has = !split.quoted.is_empty();
                (parse_html(html), if has { parse_html(&split.visible) } else { Document::default() }, has)
            }
            None => {
                let text = msg.body_text.clone().unwrap_or_default();
                let split = split_quoted_text(&text);
                let has = !split.quoted.is_empty();
                (parse_text(&text), if has { parse_text(&split.visible) } else { Document::default() }, has)
            }
        };
        let has_remote_images = full.images().iter().any(|i| matches!(i.kind(), ImageSrc::Remote(_)));
        let mut this = Self {
            backend,
            app,
            account_id,
            sender_email: email_of(&msg.from),
            sender_name: display_name(&msg.from),
            msg,
            full,
            visible,
            has_quote,
            show_quoted: false,
            details_open: false,
            more_open: false,
            images: HashMap::new(),
            images_allowed: auto_load,
            has_remote_images,
            auto_load,
            attachments_position,
            starred: false,
        };
        this.resolve_images(cx);
        if !auto_load && has_remote_images {
            this.check_sender_allowed(cx);
        }
        this
    }

    /// Pushed by the reader when the thread's star state or the relevant settings change.
    fn sync(&mut self, starred: bool, auto_load: bool, position: AttachmentsPosition, cx: &mut Context<Self>) {
        self.starred = starred;
        self.attachments_position = position;
        if auto_load != self.auto_load {
            self.auto_load = auto_load;
            if auto_load && !self.images_allowed {
                self.images_allowed = true;
                self.resolve_images(cx);
            }
        }
        cx.notify();
    }

    fn check_sender_allowed(&mut self, cx: &mut Context<Self>) {
        let (backend, account, sender) = (self.backend.clone(), self.account_id, self.sender_email.clone());
        cx.spawn(async move |this, cx| {
            let allowed = cx.background_spawn(async move { backend.is_image_allowed(account, &sender).unwrap_or(false) }).await;
            this.update(cx, |this, cx| {
                if allowed && !this.images_allowed {
                    this.images_allowed = true;
                    this.resolve_images(cx);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Starts loading every image the body references that has no slot yet: data URIs decode inline,
    /// `cid:` images come from the message's attachments, remote ones only when allowed.
    fn resolve_images(&mut self, cx: &mut Context<Self>) {
        let refs: Vec<(String, String)> = self.full.images().iter().map(|i| (i.src.clone(), i.src.clone())).collect();
        for (src, _) in refs {
            if matches!(self.images.get(&src), Some(ImageSlot::Ready(_) | ImageSlot::Loading)) {
                continue;
            }
            let kind = crate::html_render::classify_src(&src);
            match kind {
                ImageSrc::Data(uri) => {
                    let slot = decode_data_uri(uri).and_then(image_from_bytes).map_or(ImageSlot::Failed, ImageSlot::Ready);
                    self.images.insert(src, slot);
                }
                ImageSrc::Cid(cid) => match match_cid(cid, &self.msg.attachments).cloned() {
                    Some(att) => {
                        self.images.insert(src.clone(), ImageSlot::Loading);
                        let (backend, account, message_id) = (self.backend.clone(), self.account_id, self.msg.id.clone());
                        self.load_image(src, cx, move || backend.get_attachment(account, &message_id, &att.attachment_id));
                    }
                    None => {
                        self.images.insert(src, ImageSlot::Failed);
                    }
                },
                ImageSrc::Remote(url) => {
                    if self.images_allowed {
                        self.images.insert(src.clone(), ImageSlot::Loading);
                        let (backend, url) = (self.backend.clone(), url.to_string());
                        self.load_image(src, cx, move || backend.fetch_remote_image(&url).map(|i| i.bytes));
                    } else {
                        self.images.insert(src, ImageSlot::Blocked);
                    }
                }
                ImageSrc::Unsupported => {
                    self.images.insert(src, ImageSlot::Failed);
                }
            }
        }
    }

    fn load_image(&mut self, key: String, cx: &mut Context<Self>, fetch: impl FnOnce() -> anyhow::Result<Vec<u8>> + Send + 'static) {
        cx.spawn(async move |this, cx| {
            let bytes = cx.background_spawn(async move { fetch() }).await;
            this.update(cx, |this, cx| {
                let slot = bytes.ok().and_then(image_from_bytes).map_or(ImageSlot::Failed, ImageSlot::Ready);
                this.images.insert(key, slot);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn allow_sender(&mut self, cx: &mut Context<Self>) {
        let (backend, account, sender) = (self.backend.clone(), self.account_id, self.sender_email.clone());
        self.images_allowed = true;
        self.resolve_images(cx);
        cx.spawn(async move |_, cx| {
            cx.background_spawn(async move { backend.allow_images(account, &sender).ok() }).await;
        })
        .detach();
        cx.notify();
    }

    fn toast(&self, message: String, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| app.toast(message, cx)).ok();
    }

    /// Opens the full-window attachment preview (`os::preview` listens for the event).
    fn preview(&mut self, attachment: AttachmentMeta, cx: &mut Context<Self>) {
        let (account_id, message_id) = (self.account_id, self.msg.id.clone());
        self.app
            .update(cx, |_, cx| cx.emit(crate::app::MailAppEvent::PreviewAttachment { account_id, message_id, attachment }))
            .ok();
    }

    /// Asks where to save, fetches the attachment and writes it.
    fn download(&mut self, att: AttachmentMeta, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_new_path(&download_dir(), Some(&att.filename));
        let (backend, account, message_id) = (self.backend.clone(), self.account_id, self.msg.id.clone());
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = rx.await else { return };
            let result = cx
                .background_spawn(async move {
                    let bytes = backend.get_attachment(account, &message_id, &att.attachment_id)?;
                    std::fs::write(&path, bytes)?;
                    anyhow::Ok(path)
                })
                .await;
            this.update(cx, |this, cx| match result {
                Ok(path) => this.toast(t_args("reader.saved", &[("path", &path.display().to_string())]), cx),
                Err(e) => this.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx),
            })
            .ok();
        })
        .detach();
    }

    fn body_text(&self) -> String {
        match &self.msg.body_html {
            Some(_) => self.full.plain_text(),
            None => self.msg.body_text.clone().unwrap_or_default(),
        }
    }

    fn open_in_browser(&mut self, cx: &mut Context<Self>) {
        let html = match (&self.msg.body_html, &self.msg.body_text) {
            (Some(h), _) => h.clone(),
            (None, text) => format!("<pre style=\"white-space: pre-wrap\">{}</pre>", escape_html(text.as_deref().unwrap_or(""))),
        };
        let (name, allow) = (format!("message-{}", self.msg.id), self.images_allowed);
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { temp_file::open_in_browser(&name, &html, allow) }).await;
            if let Err(e) = result {
                this.update(cx, |this, cx| this.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx)).ok();
            }
        })
        .detach();
    }

    fn render_attachments(&self, p: Palette, cx: &mut Context<Self>) -> Option<Div> {
        if self.msg.attachments.is_empty() {
            return None;
        }
        Some(
            div()
                .flex()
                .flex_col()
                .child(div().mb(u(10.0)).text_size(u(13.0)).text_color(p.text2).child(attachment_label(self.msg.attachments.len(), &crate::i18n::translate)))
                .child(div().flex().flex_row().flex_wrap().gap(u(12.0)).children(self.msg.attachments.iter().enumerate().map(|(i, a)| {
                    let (att, preview) = (a.clone(), a.clone());
                    div()
                        .group("attachment")
                        .relative()
                        .child(
                            div()
                                .id(SharedString::from(format!("att-{}-{}", self.msg.id, i)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(u(12.0))
                                .min_w(u(200.0))
                                .py(u(12.0))
                                .pl(u(14.0))
                                .pr(u(48.0))
                                .rounded(u(12.0))
                                .border_1()
                                .border_color(p.hairline_strong)
                                .bg(p.surface)
                                .cursor_pointer()
                                .hover(move |s| s.shadow_sm())
                                .tooltip(tooltip(t_args("reader.preview", &[("filename", &a.filename)])))
                                .child(
                                    div()
                                        .size(u(36.0))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(u(8.0))
                                        .bg(rgb(0xe8f0fe))
                                        .text_color(rgb(0x0b57d0))
                                        .child(icon(ic::FILE, 18.0).text_color(rgb(0x0b57d0))),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .child(div().truncate().text_size(u(13.0)).text_color(p.text1).child(a.filename.clone()))
                                        .child(div().text_size(u(11.0)).text_color(p.text3).child(format_size(a.size_bytes, &crate::i18n::translate))),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| this.preview(preview.clone(), cx))),
                        )
                        .child(
                            icon_button(SharedString::from(format!("att-dl-{}-{}", self.msg.id, i)), ic::DOWNLOAD, 32.0, 16.0, p.text2, p)
                                .absolute()
                                .top(relative(0.5))
                                .mt(u(-16.0))
                                .right(u(10.0))
                                .bg(p.surface)
                                .opacity(0.0)
                                .group_hover("attachment", |s| s.opacity(1.0))
                                .tooltip(tooltip(t_args("reader.download", &[("filename", &a.filename)])))
                                .on_click(cx.listener(move |this, _, _, cx| this.download(att.clone(), cx))),
                        )
                }))),
        )
    }
}

impl Render for MessageView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal(cx);
        let msg_id = self.msg.id.clone();
        let above = self.attachments_position == AttachmentsPosition::Top;
        let doc = if self.show_quoted || !self.has_quote { &self.full } else { &self.visible };
        let on_link: crate::html_render::render::LinkHandler = Rc::new(|url, _, _| {
            if let Err(e) = open::that_detached(url) {
                log::warn!("could not open link {url}: {e}");
            }
        });
        let env = RenderEnv::new(&self.images, on_link, SharedString::from(format!("body-{msg_id}")), p.accent);
        let body = render_document(doc, &env);
        let attachments = self.render_attachments(p, cx);
        let (reply_msg, reply_all_msg, forward_msg) = (self.msg.clone(), self.msg.clone(), self.msg.clone());
        let name = self.sender_name.clone();
        let sender = self.sender_email.clone();
        let show_load_images = !self.images_allowed && self.has_remote_images;
        let id_key = |s: &str| SharedString::from(format!("{s}-{msg_id}"));

        let header = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_start()
            .gap(u(16.0))
            .child(crate::views::widgets::avatar(40.0, hex_u32(hash_color(&self.msg.from)).unwrap_or(0x0b57d0), initial_of(&name)))
            .child(
                div()
                    .min_w(u(240.0))
                    .flex_1()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(u(8.0))
                            .child(div().text_size(u(14.0)).font_weight(FontWeight::BOLD).text_color(p.text1).child(name.clone()))
                            .child(div().text_size(u(12.0)).text_color(p.text2).child(format!("<{sender}>"))),
                    )
                    .child(
                        div()
                            .id(id_key("details-toggle"))
                            .mt(u(2.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(u(4.0))
                            .text_size(u(12.0))
                            .text_color(p.text2)
                            .cursor_pointer()
                            .child(t("reader.toMe"))
                            .child(icon(ic::CHEVRON_DOWN, 14.0).text_color(p.text2))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.details_open = !this.details_open;
                                cx.notify();
                            })),
                    )
                    .when(self.details_open, |d| {
                        d.child(
                            div()
                                .mt(u(4.0))
                                .flex()
                                .flex_col()
                                .gap(u(2.0))
                                .text_size(u(12.0))
                                .text_color(p.text2)
                                .child(t_args("reader.fromLine", &[("name", &name), ("email", &sender)]))
                                .child(t_args("reader.toLine", &[("value", &self.msg.to)]))
                                .when(!self.msg.cc.is_empty(), |d| d.child(t_args("reader.ccLine", &[("value", &self.msg.cc)]))),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(u(2.0))
                    .child(div().mr(u(8.0)).text_size(u(12.0)).text_color(p.text2).child(long_date(self.msg.header_date.unwrap_or(self.msg.date))))
                    .child(
                        icon_button(id_key("star"), if self.starred { ic::STAR_FILLED } else { ic::STAR }, 36.0, 18.0, if self.starred { rgb(0xf9ab00).into() } else { p.text2 }, p)
                            .tooltip(tooltip(t(if self.starred { "reader.unstar" } else { "reader.star" })))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.app
                                    .update(cx, |app, cx| {
                                        if let Some(th) = app.reader.read(cx).thread().cloned() {
                                            app.toggle_star(&th, cx);
                                        }
                                    })
                                    .ok();
                            })),
                    )
                    .child(
                        icon_button(id_key("reply-top"), ic::REPLY, 36.0, 18.0, p.text2, p)
                            .tooltip(tooltip(t("reader.reply")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let m = reply_msg.clone();
                                this.app.update(cx, |app, cx| app.reply(&m, false, cx)).ok();
                            })),
                    )
                    .child(
                        icon_button(id_key("reply-all-top"), ic::REPLY_ALL, 36.0, 18.0, p.text2, p)
                            .tooltip(tooltip(t("reader.replyAll")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let m = reply_all_msg.clone();
                                this.app.update(cx, |app, cx| app.reply(&m, true, cx)).ok();
                            })),
                    )
                    .child(
                        div()
                            .relative()
                            .child(
                                icon_button(id_key("more"), ic::DOTS_VERTICAL, 36.0, 18.0, p.text2, p).on_click(cx.listener(|this, _, _, cx| {
                                    this.more_open = !this.more_open;
                                    cx.notify();
                                })),
                            )
                            .when(self.more_open, |d| {
                                d.child(
                                    deferred(
                                        menu_surface(p)
                                            .absolute()
                                            .top(u(40.0))
                                            .right_0()
                                            .min_w(u(180.0))
                                            .py(u(6.0))
                                            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                                                this.more_open = false;
                                                cx.notify();
                                            }))
                                            .child(menu_row(id_key("m-browser"), t("reader.openInBrowser"), p).on_click(cx.listener(|this, _, _, cx| {
                                                this.more_open = false;
                                                this.open_in_browser(cx);
                                                cx.notify();
                                            })))
                                            .child(menu_row(id_key("m-copy"), t("reader.copyText"), p).on_click(cx.listener(|this, _, _, cx| {
                                                this.more_open = false;
                                                cx.write_to_clipboard(ClipboardItem::new_string(this.body_text()));
                                                this.toast(t("reader.copied"), cx);
                                                cx.notify();
                                            }))),
                                    )
                                    .with_priority(2),
                                )
                            }),
                    ),
            );

        div()
            .pb(u(28.0))
            .mb(u(28.0))
            .border_b_1()
            .border_color(p.hairline)
            .child(header)
            .when(show_load_images, |d| {
                d.child(
                    div()
                        .id(id_key("load-images"))
                        .mt(u(4.0))
                        .ml(u(56.0))
                        .px(u(8.0))
                        .py(u(4.0))
                        .rounded(u(6.0))
                        .w_auto()
                        .text_size(u(14.0))
                        .text_color(p.text2)
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.hover))
                        .child(t_args("reader.loadImages", &[("sender", &sender)]))
                        .on_click(cx.listener(|this, _, _, cx| this.allow_sender(cx))),
                )
            })
            .child(
                div()
                    .mt(u(22.0))
                    .pl(u(56.0))
                    .flex()
                    .flex_col()
                    .when(above, |d| d.children(attachments_el(attachments.map(|a| a.mb(u(24.0))))))
                    .child(div().rounded(u(8.0)).bg(rgb(0xffffff)).p(u(12.0)).overflow_hidden().child(body))
                    .when(self.has_quote, |d| {
                        let label = t(if self.show_quoted { "reader.hideQuoted" } else { "reader.showQuoted" });
                        d.child(
                            div()
                                .id(id_key("quote-toggle"))
                                .mt(u(4.0))
                                .h(u(18.0))
                                .w_auto()
                                .flex()
                                .flex_row()
                                .items_center()
                                .self_start()
                                .px(u(8.0))
                                .rounded(u(4.0))
                                .bg(p.hover)
                                .text_size(u(11.0))
                                .text_color(p.text2)
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.hairline_strong))
                                .tooltip(tooltip(label))
                                .child("•••")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_quoted = !this.show_quoted;
                                    cx.notify();
                                })),
                        )
                    })
                    .when(!above, |d| d.children(attachments_el(self.render_attachments(p, cx).map(|a| a.mt(u(24.0))))))
                    .child(
                        div()
                            .mt(u(28.0))
                            .flex()
                            .flex_row()
                            .gap(u(12.0))
                            .child(pill_button(id_key("reply"), t("reader.reply"), Some(ic::REPLY), p).on_click(cx.listener(move |this, _, _, cx| {
                                let m = forward_msg.clone();
                                this.app.update(cx, |app, cx| app.reply(&m, false, cx)).ok();
                            })))
                            .child(pill_button(id_key("forward"), t("reader.forward"), Some(ic::FORWARD), p).on_click(cx.listener(move |this, _, _, cx| {
                                let m = this.msg.clone();
                                this.app.update(cx, |app, cx| app.forward(&m, cx)).ok();
                            }))),
                    ),
            )
    }
}

fn attachments_el(a: Option<Div>) -> impl Iterator<Item = Div> {
    a.into_iter()
}

fn menu_row(id: SharedString, label: String, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .px(u(16.0))
        .py(u(8.0))
        .text_size(u(13.0))
        .text_color(p.text1)
        .cursor_pointer()
        .hover(move |s| s.bg(p.surface_raised))
        .child(label)
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    fn att(name: &str) -> AttachmentMeta {
        AttachmentMeta { filename: name.into(), mime_type: "image/png".into(), size_bytes: 1, attachment_id: format!("id-{name}") }
    }

    #[test]
    fn cid_matches_attachment_names() {
        let atts = [att("logo.png"), att("photo.jpg")];
        assert_eq!(match_cid("logo.png@01D5.AB12", &atts).unwrap().filename, "logo.png");
        assert_eq!(match_cid("LOGO.PNG", &atts).unwrap().filename, "logo.png");
        assert_eq!(match_cid("<photo.jpg@x>", &atts).unwrap().filename, "photo.jpg");
        assert_eq!(match_cid("photo@x", &atts).unwrap().filename, "photo.jpg");
        assert!(match_cid("other@x", &atts).is_none());
        assert!(match_cid("", &atts).is_none());
    }
}
