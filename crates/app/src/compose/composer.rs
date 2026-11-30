//! One composer (port of `Composer.tsx`): the state and behaviour behind a floating compose window or
//! the inline reply under a conversation. Rendering lives in [`super::view`].
//!
//! The body is a multi-line text field holding Markdown; the toolbar edits that text
//! ([`super::markdown`]). The signature and, for a forward, the quoted original are HTML blocks kept
//! beside the field ([`super::blocks`]) and appended when the message is built ([`super::draft`]).
//!
//! * **Autosave**: every change (re)starts a 3 s timer; when it fires the draft is saved with
//!   `save_draft`, the returned id is remembered so later saves update the same Gmail draft. Saves
//!   never overlap (a change during a save queues one more). Closing flushes a pending save; Discard
//!   deletes the draft, also when a save was still in flight (`discarded`).
//! * **Send**: validates recipients and size, builds the payload and hands it to `send` (the outbox
//!   holds it for the undo-send window); the composer closes at once.
//! * **Attachments**: picker, drops and pasted images share one path; the 25 MB check reads file
//!   metadata before any bytes ([`super::attachments`]).

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gn_core::address::email_of;
use gn_core::attachment_limits::{MAX_MESSAGE_BYTES, would_exceed_limit};
use gn_core::send_as::{SendAsAlias, sendable_aliases};
use gn_core::{ComposeAttachment, ComposeSeed, LabelRow, LabelType, MailBackend};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;

use super::attachments::{AttachError, IncomingFile, encode, fits, pasted_image_name, read_paths};
use super::draft::Draft;
use super::markdown::{self, Edit, LinePrefix};
use super::pickers::{DrivePicker, LayoutPicker, PickerEvent, SlotPicker};
use super::recipients::{RecipientEvent, RecipientField, chip_is_valid};
use super::slots::proposal_markdown;
use super::urls::{normalize_link_target, normalize_web_url};
use super::view::parse_block;
use crate::app::MailApp;
use crate::html_render::Document;
use crate::i18n::{self, t, t_args};

const AUTOSAVE_MS: u64 = 3000;

/// What a composer tells its host.
pub enum ComposerEvent {
    /// The composer is done (sent, discarded or closed); the host drops it.
    Closed,
}

/// Which popover of the composer is open (at most one).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Menu {
    None,
    From,
    Send,
    Emoji,
    More,
    Link,
    Image,
}

/// The full-window modal a composer is showing.
pub enum Modal {
    Drive(Entity<DrivePicker>),
    Slots(Entity<SlotPicker>),
    Layout(Entity<LayoutPicker>),
}

impl Modal {
    pub fn view(&self) -> AnyView {
        match self {
            Modal::Drive(v) => v.clone().into(),
            Modal::Slots(v) => v.clone().into(),
            Modal::Layout(v) => v.clone().into(),
        }
    }
}

/// Everything a composer needs to open.
pub struct ComposerInit {
    pub account_id: i64,
    pub account_email: String,
    pub aliases: Vec<SendAsAlias>,
    /// The signature a blank new message starts with.
    pub new_signature: Option<String>,
    /// The Gmail address the message goes out from when the seed names none.
    pub default_from: String,
    pub seed: ComposeSeed,
    pub inline: bool,
    pub app: WeakEntity<MailApp>,
    pub backend: Arc<dyn MailBackend>,
}

pub struct ComposerView {
    pub(super) backend: Arc<dyn MailBackend>,
    pub(super) app: WeakEntity<MailApp>,
    pub(super) account_id: i64,
    pub(super) aliases: Vec<SendAsAlias>,
    /// Everything that is not a text field: From, signature, quote, attachments, labels, threading.
    pub(super) draft: Draft,
    pub(super) to: Entity<RecipientField>,
    pub(super) cc: Entity<RecipientField>,
    pub(super) bcc: Entity<RecipientField>,
    pub(super) subject: Entity<InputState>,
    pub(super) body: Entity<TextareaState>,
    pub(super) link_text: Entity<InputState>,
    pub(super) link_url: Entity<InputState>,
    pub(super) image_url: Entity<InputState>,
    pub(super) show_cc: bool,
    pub(super) show_bcc: bool,
    pub inline: bool,
    pub(super) minimized: bool,
    pub(super) maximized: bool,
    pub(super) show_formatting: bool,
    pub(super) menu: Menu,
    pub(super) labels_open: bool,
    pub(super) labels: Vec<LabelRow>,
    pub(super) link_error: bool,
    pub(super) image_error: bool,
    /// Selection of the body when a popover opened (its fields steal focus).
    pub(super) saved_selection: Range<usize>,
    pub(super) notice: Option<String>,
    pub(super) quote_open: bool,
    /// The signature a blank message starts with (the "insert signature" button restores it).
    pub(super) new_signature: Option<String>,
    /// Parsed signature / quoted original, cached so a frame never re-parses them.
    pub(super) sig_doc: Option<Arc<Document>>,
    pub(super) quote_doc: Option<Arc<Document>>,
    pub(super) modal: Option<Modal>,
    modal_sub: Option<Subscription>,
    autosave: Option<Task<()>>,
    dirty: bool,
    saving: bool,
    save_again: bool,
    closed: bool,
    discarded: Arc<AtomicBool>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<ComposerEvent> for ComposerView {}

/// The extension of a pasted image's format and its MIME type.
fn image_kind(format: ImageFormat) -> (&'static str, &'static str) {
    match format {
        ImageFormat::Png => ("png", "image/png"),
        ImageFormat::Jpeg => ("jpg", "image/jpeg"),
        ImageFormat::Webp => ("webp", "image/webp"),
        ImageFormat::Gif => ("gif", "image/gif"),
        ImageFormat::Svg => ("svg", "image/svg+xml"),
        ImageFormat::Bmp => ("bmp", "image/bmp"),
        ImageFormat::Tiff => ("tiff", "image/tiff"),
        ImageFormat::Ico => ("ico", "image/x-icon"),
        ImageFormat::Pnm => ("pnm", "image/x-portable-anymap"),
    }
}

impl ComposerView {
    pub fn new(init: ComposerInit, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let ComposerInit { account_id, account_email, aliases, new_signature, default_from, seed, inline, app, backend } = init;
        let draft = Draft::from_seed(&seed, &default_from, &aliases, &account_email, new_signature.as_deref());
        let field = |placeholder: &str, initial: Vec<String>, window: &mut Window, cx: &mut Context<Self>| {
            let (b, ph) = (backend.clone(), placeholder.to_string());
            cx.new(|cx| RecipientField::new(b, account_id, ph, initial, window, cx))
        };
        let to = field(&t("composer.recipients"), draft.to.clone(), window, cx);
        let cc = field(&t("composer.carbonCopy"), draft.cc.clone(), window, cx);
        let bcc = field(&t("composer.blindCarbonCopy"), draft.bcc.clone(), window, cx);
        let subject = cx.new(|cx| InputState::new(window, cx).placeholder(t("composer.subject")));
        subject.update(cx, |s, cx| s.set_value(draft.subject.clone(), window, cx));
        let body = cx.new(|cx| TextareaState::new(window, cx));
        body.update(cx, |s, cx| s.set_value(draft.body.clone(), window, cx));
        let link_text = cx.new(|cx| InputState::new(window, cx).placeholder(t("composer.linkTextPlaceholder")));
        let link_url = cx.new(|cx| InputState::new(window, cx).placeholder(t("composer.linkUrlPlaceholder")));
        let image_url = cx.new(|cx| InputState::new(window, cx).placeholder(t("composer.imageUrlPlaceholder")));

        let mut subs = Vec::new();
        for f in [&to, &cc, &bcc] {
            subs.push(cx.subscribe(f, |this: &mut Self, _, _: &RecipientEvent, cx| this.schedule_autosave(cx)));
        }
        subs.push(cx.subscribe(&subject, |this: &mut Self, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                this.schedule_autosave(cx);
                cx.notify();
            }
        }));
        subs.push(cx.subscribe_in(&body, window, |this: &mut Self, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => this.schedule_autosave(cx),
            // Ctrl+Enter sends, as in Gmail.
            InputEvent::PressEnter { secondary: true, .. } => this.send(window, cx),
            _ => {}
        }));
        subs.push(cx.subscribe_in(&link_url, window, |this: &mut Self, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.apply_link(window, cx);
            }
        }));
        subs.push(cx.subscribe_in(&image_url, window, |this: &mut Self, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.apply_image(window, cx);
            }
        }));

        let show_cc = !draft.cc.is_empty();
        let show_bcc = !draft.bcc.is_empty();
        let reply = draft.thread_id.is_some();
        let mut this = Self {
            backend,
            app,
            account_id,
            aliases,
            draft,
            to,
            cc,
            bcc,
            subject,
            body,
            link_text,
            link_url,
            image_url,
            show_cc,
            show_bcc,
            inline,
            minimized: false,
            maximized: false,
            show_formatting: false,
            menu: Menu::None,
            labels_open: false,
            labels: Vec::new(),
            link_error: false,
            image_error: false,
            saved_selection: 0..0,
            notice: None,
            quote_open: true,
            new_signature,
            sig_doc: None,
            quote_doc: None,
            modal: None,
            modal_sub: None,
            autosave: None,
            dirty: false,
            saving: false,
            save_again: false,
            closed: false,
            discarded: Arc::new(AtomicBool::new(false)),
            _subs: subs,
        };
        // A reply starts in the body; everything else in the recipients.
        if reply {
            this.focus_body(window, cx);
        } else {
            this.to.update(cx, |f, cx| f.focus(window, cx));
        }
        this.refresh_docs();
        this
    }

    // --- queries -------------------------------------------------------------------------------------

    pub fn is_maximized(&self) -> bool {
        self.maximized
    }

    /// Brings the composer back from minimised and focuses its body.
    pub fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.minimized = false;
        self.focus_body(window, cx);
        cx.notify();
    }

    pub fn account_id(&self) -> i64 {
        self.account_id
    }

    pub fn thread_id(&self) -> Option<&str> {
        self.draft.thread_id.as_deref()
    }

    pub fn draft_id(&self) -> Option<&str> {
        self.draft.draft_id.as_deref()
    }

    /// The pickable From addresses: sendable aliases, only offered when there are at least two (a
    /// single-address account keeps the plain chrome).
    pub(super) fn pickable(&self) -> Vec<SendAsAlias> {
        let list = sendable_aliases(&self.aliases);
        if list.len() > 1 { list } else { Vec::new() }
    }

    /// Everything the user edited, as a [`Draft`].
    pub fn snapshot(&self, cx: &App) -> Draft {
        let mut d = self.draft.clone();
        d.to = self.to.read(cx).addresses(cx);
        d.cc = self.cc.read(cx).addresses(cx);
        d.bcc = self.bcc.read(cx).addresses(cx);
        d.subject = self.subject.read(cx).value().to_string();
        d.body = self.body.read(cx).value().to_string();
        d
    }

    pub(super) fn focus_body(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.body.update(cx, |s, cx| s.focus(window, cx));
    }

    pub(super) fn set_notice(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        self.notice = text;
        cx.notify();
    }

    // --- window chrome -------------------------------------------------------------------------------

    pub(super) fn toggle_minimized(&mut self, cx: &mut Context<Self>) {
        self.minimized = !self.minimized;
        self.maximized = false;
        self.menu = Menu::None;
        cx.notify();
    }

    pub(super) fn toggle_maximized(&mut self, cx: &mut Context<Self>) {
        self.maximized = !self.maximized;
        self.minimized = false;
        self.menu = Menu::None;
        cx.notify();
    }

    pub(super) fn set_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.menu = if self.menu == menu { Menu::None } else { menu };
        self.labels_open = false;
        cx.notify();
    }

    pub(super) fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu != Menu::None {
            self.menu = Menu::None;
            self.labels_open = false;
            cx.notify();
        }
    }

    // --- aliases and From ----------------------------------------------------------------------------

    /// A fresher alias list arrived (the server refresh after the cache read). Never blanks the picker.
    pub fn set_aliases(&mut self, aliases: Vec<SendAsAlias>, cx: &mut Context<Self>) {
        if aliases.is_empty() {
            return;
        }
        self.aliases = aliases;
        cx.notify();
    }

    /// Switches the From address (and the signature with it, see [`Draft::set_from`]).
    pub(super) fn change_from(&mut self, email: &str, cx: &mut Context<Self>) {
        self.draft.set_from(email, &self.aliases);
        self.menu = Menu::None;
        self.schedule_autosave(cx);
        cx.notify();
        self.refresh_docs();
    }

    /// Re-parses the signature and quoted blocks after either changed.
    pub(super) fn refresh_docs(&mut self) {
        self.sig_doc = self.draft.signature_html.as_deref().map(|h| Arc::new(parse_block(h)));
        self.quote_doc = self.draft.quoted_html.as_deref().map(|h| Arc::new(parse_block(h)));
    }

    pub(super) fn modal_is_drive(&self) -> bool {
        matches!(self.modal, Some(Modal::Drive(_)))
    }

    pub(super) fn modal_is_slots(&self) -> bool {
        matches!(self.modal, Some(Modal::Slots(_)))
    }

    pub(super) fn modal_is_layout(&self) -> bool {
        matches!(self.modal, Some(Modal::Layout(_)))
    }

    /// The full-window modal this composer is showing, for the host to paint above everything.
    pub fn modal_view(&self) -> Option<AnyView> {
        self.modal.as_ref().map(Modal::view)
    }

    /// Opens the system print dialog for the message as composed.
    pub(super) fn print(&mut self, cx: &mut Context<Self>) {
        let html = self.printable_html(cx);
        if let Some(app) = self.app.upgrade() {
            crate::os::print::print_thread(&app, html, cx);
        }
    }

    pub(super) fn remove_signature(&mut self, cx: &mut Context<Self>) {
        self.draft.signature_html = None;
        self.schedule_autosave(cx);
        self.refresh_docs();
        cx.notify();
    }

    /// "Insert signature": puts the signature of the From address back.
    pub(super) fn insert_signature(&mut self, signature: Option<String>, cx: &mut Context<Self>) {
        let own = gn_core::send_as::find_alias(&self.aliases, &self.draft.from).map(|a| a.signature).filter(|s| !s.trim().is_empty());
        if let Some(sig) = own.or(signature) {
            self.draft.signature_html = Some(sig);
            self.refresh_docs();
            self.schedule_autosave(cx);
            cx.notify();
        }
    }

    // --- autosave ------------------------------------------------------------------------------------

    pub(super) fn schedule_autosave(&mut self, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        self.dirty = true;
        self.autosave = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(AUTOSAVE_MS)).await;
            this.update(cx, |this, cx| this.save_now(cx)).ok();
        }));
        cx.notify();
    }

    fn save_now(&mut self, cx: &mut Context<Self>) {
        self.autosave = None;
        if self.closed || !self.dirty {
            return;
        }
        if self.saving {
            self.save_again = true;
            return;
        }
        let draft = self.snapshot(cx);
        if draft.is_blank() && draft.draft_id.is_none() {
            self.dirty = false;
            return;
        }
        self.dirty = false;
        self.saving = true;
        let payload = draft.to_payload(&self.aliases);
        let (backend, account, draft_id, discarded) = (self.backend.clone(), self.account_id, draft.draft_id.clone(), self.discarded.clone());
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let id = backend.save_draft(account, draft_id.as_deref(), payload)?;
                    // Discard raced with this save: the draft it just wrote must not survive.
                    if discarded.load(Ordering::SeqCst) {
                        backend.discard_draft(account, &id)?;
                    }
                    anyhow::Ok(id)
                })
                .await;
            this.update(cx, |this, cx| {
                this.saving = false;
                match result {
                    Ok(id) => this.draft.draft_id = Some(id),
                    Err(e) => log::warn!("draft autosave failed: {e:#}"),
                }
                if this.save_again && !this.closed {
                    this.save_again = false;
                    this.dirty = true;
                    this.save_now(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Saves outside the entity's lifetime, for a close with unsaved edits.
    fn flush_on_close(&mut self, cx: &mut Context<Self>) {
        self.autosave = None;
        if !self.dirty {
            return;
        }
        let draft = self.snapshot(cx);
        if draft.is_blank() && draft.draft_id.is_none() {
            return;
        }
        let payload = draft.to_payload(&self.aliases);
        let (backend, account, draft_id) = (self.backend.clone(), self.account_id, draft.draft_id.clone());
        cx.background_spawn(async move {
            if let Err(e) = backend.save_draft(account, draft_id.as_deref(), payload) {
                log::warn!("draft save on close failed: {e:#}");
            }
        })
        .detach();
    }

    // --- closing -------------------------------------------------------------------------------------

    /// The close button: the draft is kept (saved first when edits are pending).
    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        self.flush_on_close(cx);
        self.closed = true;
        cx.emit(ComposerEvent::Closed);
    }

    /// Closes without saving anything further (the host replaces this composer by another one).
    pub fn close_saved(&mut self, cx: &mut Context<Self>) {
        self.close(cx);
    }

    /// The trash button: the saved draft is deleted too.
    pub(super) fn discard(&mut self, cx: &mut Context<Self>) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.autosave = None;
        self.discarded.store(true, Ordering::SeqCst);
        if let Some(id) = self.draft.draft_id.clone() {
            let (backend, account) = (self.backend.clone(), self.account_id);
            let app = self.app.clone();
            cx.spawn(async move |_, cx| {
                let result = cx.background_spawn(async move { backend.discard_draft(account, &id) }).await;
                if let Err(e) = result {
                    log::warn!("discard draft failed: {e:#}");
                    app.update(cx, |app, cx| app.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx)).ok();
                }
            })
            .detach();
        }
        cx.emit(ComposerEvent::Closed);
    }

    // --- send ----------------------------------------------------------------------------------------

    pub(super) fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.snapshot(cx);
        if draft.to.is_empty() {
            self.set_notice(Some(t("composer.needRecipient")), cx);
            self.to.update(cx, |f, cx| f.focus(window, cx));
            return;
        }
        let all: Vec<&String> = draft.to.iter().chain(&draft.cc).chain(&draft.bcc).collect();
        if let Some(bad) = all.iter().find(|a| !chip_is_valid(a)) {
            self.set_notice(Some(t_args("composer.invalidRecipient", &[("address", &email_of(bad))])), cx);
            return;
        }
        // A draft saved by an older build can still be over the limit: refuse here too rather than
        // queueing a send Gmail will reject.
        if would_exceed_limit(&draft.attachments, &[]) {
            self.set_notice(Some(self.too_large_message()), cx);
            return;
        }
        self.closed = true;
        self.autosave = None;
        let payload = draft.to_payload(&self.aliases);
        let (backend, account, app) = (self.backend.clone(), self.account_id, self.app.clone());
        cx.spawn(async move |_, cx| {
            let result = cx.background_spawn(async move { backend.send(account, payload) }).await;
            if let Err(e) = result {
                log::warn!("send failed: {e:#}");
                app.update(cx, |app, cx| app.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx)).ok();
            }
        })
        .detach();
        cx.emit(ComposerEvent::Closed);
    }

    fn too_large_message(&self) -> String {
        let limit = gn_core::format_size::format_size(MAX_MESSAGE_BYTES, &i18n::translate);
        t_args("composer.attachTooLarge", &[("limit", &limit)])
    }

    // --- attachments ---------------------------------------------------------------------------------

    /// Opens the system file picker.
    pub(super) fn pick_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: None });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            this.update(cx, |this, cx| this.add_paths(paths, cx)).ok();
        })
        .detach();
    }

    /// Attaches files from disk (picker or drop).
    pub fn add_paths(&mut self, paths: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        let current = self.draft.attachments.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    read_paths(&current, &paths).map(|files| files.into_iter().map(encode).collect::<Vec<ComposeAttachment>>())
                })
                .await;
            this.update(cx, |this, cx| match result {
                Ok(added) => this.push_attachments(added, cx),
                Err(AttachError::TooLarge) => this.set_notice(Some(this.too_large_message()), cx),
                Err(AttachError::Unreadable(name)) => this.set_notice(Some(t_args("composer.attachFailed", &[("name", &name)])), cx),
            })
            .ok();
        })
        .detach();
    }

    fn push_attachments(&mut self, added: Vec<ComposeAttachment>, cx: &mut Context<Self>) {
        if added.is_empty() {
            return;
        }
        // Files may have been added while these were read: check once more against the sum.
        let incoming: Vec<u64> = added.iter().map(|a| gn_core::attachment_limits::base64_bytes(&a.content_base64)).collect();
        if !fits(&self.draft.attachments, &incoming) {
            self.set_notice(Some(self.too_large_message()), cx);
            return;
        }
        self.notice = None;
        self.draft.attachments.extend(added);
        self.schedule_autosave(cx);
    }

    pub(super) fn remove_attachment(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.draft.attachments.len() {
            self.draft.attachments.remove(index);
            self.schedule_autosave(cx);
        }
    }

    /// Pasting a screenshot attaches it (Gmail inlines pasted images as CID parts; the MIME builder has
    /// no multipart/related support, so this attaches instead — the image still reaches the recipient).
    /// Copied files attach too. Returns whether the paste was consumed; text pastes fall through to the
    /// field's own handling.
    pub fn handle_paste(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) -> bool {
        let mut files = Vec::new();
        let mut paths = Vec::new();
        for entry in item.entries() {
            match entry {
                ClipboardEntry::Image(image) => {
                    let (ext, mime) = image_kind(image.format);
                    let taken: Vec<ComposeAttachment> =
                        self.draft.attachments.iter().cloned().chain(files.iter().map(|f: &IncomingFile| encode(f.clone()))).collect();
                    files.push(IncomingFile { name: pasted_image_name(&taken, ext), mime: mime.to_string(), bytes: image.bytes.clone() });
                }
                ClipboardEntry::ExternalPaths(p) => paths.extend(p.paths().iter().cloned()),
                ClipboardEntry::String(_) => {}
            }
        }
        if files.is_empty() && paths.is_empty() {
            return false;
        }
        if !files.is_empty() {
            let sizes: Vec<u64> = files.iter().map(|f| f.bytes.len() as u64).collect();
            if fits(&self.draft.attachments, &sizes) {
                self.notice = None;
                self.draft.attachments.extend(files.into_iter().map(encode));
                self.schedule_autosave(cx);
            } else {
                self.set_notice(Some(self.too_large_message()), cx);
            }
        }
        self.add_paths(paths, cx);
        true
    }

    // --- text edits ----------------------------------------------------------------------------------

    fn body_state(&self, cx: &App) -> (String, Range<usize>) {
        let s = self.body.read(cx);
        (s.value().to_string(), s.selected_range())
    }

    /// Applies a Markdown edit to the body and puts the caret/selection where the edit says.
    pub(super) fn apply_edit(&mut self, edit: Edit, window: &mut Window, cx: &mut Context<Self>) {
        self.body.update(cx, |s, cx| {
            s.set_selected_range(edit.range.clone(), cx);
            s.replace(edit.insert.clone(), window, cx);
            s.set_selected_range(edit.selection.clone(), cx);
            s.focus(window, cx);
        });
        self.schedule_autosave(cx);
    }

    pub(super) fn wrap_selection(&mut self, left: &str, right: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (text, sel) = self.body_state(cx);
        self.apply_edit(markdown::wrap(&text, sel, left, right), window, cx);
    }

    pub(super) fn toggle_line_prefix(&mut self, prefix: LinePrefix, window: &mut Window, cx: &mut Context<Self>) {
        let (text, sel) = self.body_state(cx);
        self.apply_edit(markdown::toggle_prefix(&text, sel, prefix), window, cx);
    }

    pub(super) fn insert_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (text, sel) = self.body_state(cx);
        self.apply_edit(markdown::code(&text, sel), window, cx);
    }

    pub(super) fn remove_formatting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (text, sel) = self.body_state(cx);
        self.apply_edit(markdown::strip_formatting(&text, sel), window, cx);
    }

    /// Inserts text at the caret, replacing the selection (emoji, Drive link, proposed times).
    pub(super) fn insert_text(&mut self, what: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (text, sel) = self.body_state(cx);
        self.apply_edit(markdown::insert(&text, sel, what), window, cx);
    }

    /// Like [`Self::insert_text`] but at the selection captured when a popover opened.
    fn insert_at_saved(&mut self, what: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (text, _) = self.body_state(cx);
        let sel = self.saved_selection.clone();
        self.apply_edit(markdown::insert(&text, sel, what), window, cx);
    }

    pub(super) fn insert_emoji(&mut self, emoji: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = Menu::None;
        self.insert_text(emoji, window, cx);
    }

    /// Opens the link popover, capturing the body selection and pre-filling the display text with it.
    pub(super) fn open_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu == Menu::Link {
            self.menu = Menu::None;
            cx.notify();
            return;
        }
        let (text, sel) = self.body_state(cx);
        let selected = text.get(sel.clone()).unwrap_or("").to_string();
        self.saved_selection = sel;
        self.link_text.update(cx, |s, cx| s.set_value(selected, window, cx));
        self.link_url.update(cx, |s, cx| s.set_value("", window, cx));
        self.link_error = false;
        self.menu = Menu::Link;
        let handle = self.link_url.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    /// Inserts a link, or wraps the selection in one. `mailto:` is accepted besides web addresses.
    pub(super) fn apply_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.link_url.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let Some(href) = normalize_link_target(&raw) else {
            self.link_error = true;
            cx.notify();
            return;
        };
        let label = self.link_text.read(cx).value().trim().to_string();
        let (text, _) = self.body_state(cx);
        let edit = markdown::link(&text, self.saved_selection.clone(), if label.is_empty() { &raw } else { &label }, &href);
        self.menu = Menu::None;
        self.link_error = false;
        self.apply_edit(edit, window, cx);
    }

    pub(super) fn open_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu == Menu::Image {
            self.menu = Menu::None;
            cx.notify();
            return;
        }
        self.saved_selection = self.body_state(cx).1;
        self.image_url.update(cx, |s, cx| s.set_value("", window, cx));
        self.image_error = false;
        self.menu = Menu::Image;
        let handle = self.image_url.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    pub(super) fn apply_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.image_url.read(cx).value().to_string();
        let Some(src) = normalize_web_url(&raw) else {
            self.image_error = true;
            cx.notify();
            return;
        };
        let (text, _) = self.body_state(cx);
        let edit = markdown::image(&text, self.saved_selection.clone(), &src);
        self.menu = Menu::None;
        self.image_error = false;
        self.apply_edit(edit, window, cx);
    }

    // --- labels --------------------------------------------------------------------------------------

    /// Loads the account's labels each time the labels list opens (a label created elsewhere shows up).
    pub(super) fn toggle_labels(&mut self, cx: &mut Context<Self>) {
        self.labels_open = !self.labels_open;
        if self.labels_open {
            let (backend, account) = (self.backend.clone(), self.account_id);
            cx.spawn(async move |this, cx| {
                let rows = cx.background_spawn(async move { backend.list_labels(account) }).await;
                this.update(cx, |this, cx| {
                    if let Ok(rows) = rows {
                        this.labels = rows.into_iter().filter(|l| l.kind == LabelType::User).collect();
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    pub(super) fn toggle_label(&mut self, id: &str, cx: &mut Context<Self>) {
        match self.draft.label_ids.iter().position(|l| l == id) {
            Some(i) => {
                self.draft.label_ids.remove(i);
            }
            None => self.draft.label_ids.push(id.to_string()),
        }
        self.schedule_autosave(cx);
    }

    // --- modals --------------------------------------------------------------------------------------

    fn show_modal(&mut self, modal: Modal, sub: Subscription, cx: &mut Context<Self>) {
        self.menu = Menu::None;
        self.modal = Some(modal);
        self.modal_sub = Some(sub);
        cx.notify();
    }

    pub fn close_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modal = None;
        self.modal_sub = None;
        self.focus_body(window, cx);
        cx.notify();
    }

    pub(super) fn open_drive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.saved_selection = self.body_state(cx).1;
        let (backend, account) = (self.backend.clone(), self.account_id);
        let picker = cx.new(|cx| DrivePicker::new(backend, account, window, cx));
        let sub = cx.subscribe_in(&picker, window, |this: &mut Self, _, ev: &PickerEvent<gn_core::DriveFile>, window, cx| {
            match ev {
                PickerEvent::Done(file) => {
                    if let Some(md) = super::drive_files::file_markdown(file) {
                        this.close_modal(window, cx);
                        this.insert_at_saved(&format!("{md} "), window, cx);
                        return;
                    }
                    this.close_modal(window, cx);
                }
                PickerEvent::Dismiss => this.close_modal(window, cx),
            }
        });
        self.show_modal(Modal::Drive(picker), sub, cx);
    }

    pub(super) fn open_slots(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.saved_selection = self.body_state(cx).1;
        let (backend, account) = (self.backend.clone(), self.account_id);
        let picker = cx.new(|cx| SlotPicker::new(backend, account, cx));
        let sub = cx.subscribe_in(&picker, window, |this: &mut Self, _, ev: &PickerEvent<Vec<gn_core::Interval>>, window, cx| match ev {
            PickerEvent::Done(slots) => {
                let subject = this.subject.read(cx).value().to_string();
                let title = if subject.trim().is_empty() { t("composer.newMessage") } else { subject };
                let block = proposal_markdown(slots, &title, &t("slots.intro"), i18n::language());
                this.close_modal(window, cx);
                this.insert_at_saved(&block, window, cx);
            }
            PickerEvent::Dismiss => this.close_modal(window, cx),
        });
        self.show_modal(Modal::Slots(picker), sub, cx);
    }

    pub(super) fn open_layouts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        let current_html = markdown::to_html(&self.body.read(cx).value());
        let picker = cx.new(|cx| LayoutPicker::new(backend, current_html, window, cx));
        let sub = cx.subscribe_in(&picker, window, |this: &mut Self, _, ev: &PickerEvent<String>, window, cx| match ev {
            PickerEvent::Done(markdown) => this.apply_layout(markdown.clone(), window, cx),
            PickerEvent::Dismiss => this.close_modal(window, cx),
        });
        self.show_modal(Modal::Layout(picker), sub, cx);
    }

    /// Replaces the body by a layout, keeping only the signature. Anything else — a reply's quoted
    /// thread, a Drive link, a slot list — is about to be replaced, so confirm when there is something
    /// to lose; an effectively empty body is the common path and must not prompt.
    fn apply_layout(&mut self, markdown: String, window: &mut Window, cx: &mut Context<Self>) {
        let has_content = !self.body.read(cx).value().trim().is_empty() || self.draft.quoted_html.is_some();
        if !has_content {
            self.replace_body(markdown, window, cx);
            return;
        }
        let msg = t("layout.applyConfirm");
        let (yes, no) = (t("composer.applyLink"), t("common.cancel"));
        let answer = window.prompt(PromptLevel::Warning, &msg, None, &[yes.as_str(), no.as_str()], cx);
        cx.spawn_in(window, async move |this, cx| {
            let confirmed = answer.await == Ok(0);
            this.update_in(cx, |this, window, cx| {
                if confirmed {
                    this.replace_body(markdown, window, cx);
                } else {
                    this.close_modal(window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn replace_body(&mut self, markdown: String, window: &mut Window, cx: &mut Context<Self>) {
        self.draft.quoted_html = None;
        self.quote_doc = None;
        self.body.update(cx, |s, cx| s.replace_all(markdown, window, cx));
        self.close_modal(window, cx);
        self.schedule_autosave(cx);
    }

    // --- misc ----------------------------------------------------------------------------------------

    pub(super) fn toggle_plain_text(&mut self, cx: &mut Context<Self>) {
        self.draft.plain_text = !self.draft.plain_text;
        self.show_formatting &= !self.draft.plain_text;
        self.menu = Menu::None;
        self.schedule_autosave(cx);
    }

    /// The composed message as a printable HTML document (title: the subject).
    pub fn printable_html(&self, cx: &App) -> String {
        let d = self.snapshot(cx);
        let title = if d.subject.trim().is_empty() { t("composer.newMessage") } else { d.subject.clone() };
        format!("<!doctype html><html><head><title>{}</title></head><body>{}</body></html>", markdown::escape_html(&title), d.html())
    }

}
