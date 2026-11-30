//! The composer: a native port of `Composer.tsx`, `RecipientField.tsx`, `RichTextToolbar.tsx` and
//! `components/compose/*`.
//!
//! # Approach
//!
//! The body is a native multi-line text field holding **Markdown** (the Electron composer was a
//! `contentEditable` with `execCommand`, which has no counterpart in a native UI). The formatting toolbar
//! inserts/wraps Markdown (bold, italic, strikethrough, link, lists, quote, code); on send and on draft
//! save [`markdown::to_html`] renders it to the `html` part (raw HTML in the source is escaped, a single
//! newline is a line break, paragraphs are `<div>`s like Gmail's editor writes) and the source itself is
//! the `text` part.
//!
//! Seeds arrive as HTML (a reopened draft, a template, a forward, the signature). [`html_md::to_markdown`]
//! flattens the editable part to Markdown. Two blocks stay HTML, are never flattened and are appended at
//! send time ([`blocks`]): the **signature** (`<div data-signature="1">`, the marker the Electron composer
//! used, so drafts from either build reopen alike) and the **quoted original** of a forward
//! (`<div data-compose-quoted="1">`). That round-trips best: a signature with a logo and links, or a
//! forwarded newsletter, survives byte for byte, and reopening a draft finds both blocks again by marker.
//! What the Markdown subset cannot express (colours, fonts, alignment, underline) is lost when a draft
//! written elsewhere is reopened for editing — the price of a native text field.
//!
//! # Layout of this module
//!
//! * [`host`] — [`install`], the overlay that owns every composer and the outbox strip; [`is_open`],
//!   [`can_undo_send`], [`undo_send`] for the shortcut layer.
//! * [`composer`] / [`view`] — one composer: state/behaviour and rendering.
//! * [`recipients`] — To/Cc/Bcc chips with debounced autocomplete.
//! * [`pickers`] — Drive picker, propose-times picker, layout (template) picker.
//! * [`outbox`] — the "Sending… Undo" strip.
//! * [`draft`], [`markdown`], [`html_md`], [`blocks`], [`attachments`], [`slots`], [`drive_files`],
//!   [`urls`] — UI-free logic with unit tests.
//!
//! Not ported: underline, alignment, indent, text size/colour (no Markdown form), the spell-check toggle
//! (gpui has no spell checker) and the inline contentEditable undo of template application (the text
//! field has its own undo, which covers it).

mod attachments;
pub mod blocks;
mod composer;
pub mod draft;
mod drive_files;
mod host;
pub mod html_md;
pub mod markdown;
mod outbox;
mod pickers;
mod recipients;
mod slots;
mod ui;
mod urls;
mod view;

use gpui_kit::*;

use crate::app::MailApp;

pub use composer::{ComposerEvent, ComposerInit, ComposerView};
pub use draft::Draft;
pub use host::{ComposeHost, can_undo_send, is_open, new_message_signature, undo_send};

/// Adds the composer host to `app` as a full-window overlay. It opens composers for
/// `MailAppEvent::Compose` and shows the outbox strip.
pub fn install(app: &Entity<MailApp>, window: &mut Window, cx: &mut App) {
    let host = cx.new(|cx| ComposeHost::new(app.clone(), window, cx));
    host::register(&host, cx);
    app.update(cx, |app, cx| app.add_overlay(host.into(), cx));
}
