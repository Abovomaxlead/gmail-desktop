//! Thread mutations on `MailApp`, ported from `App.tsx`: optimistic removal (the row fades out while the
//! Gmail call runs; a failure puts it back at its old position and toasts), optimistic in-place patches
//! (read/star/important/labels), the label-delta based Undo toasts, bulk actions, snooze, and the reply/
//! forward seed builders that hand a `ComposeSeed` to whoever owns the composer.

use std::sync::Arc;

use gn_core::forward::forward_seed;
use gn_core::reply::reply_draft;
use gn_core::undo::{LabelDelta, inverse_delta, is_empty_delta};
use gn_core::view::View;
use gn_core::{BulkAction, ComposeAttachment, ComposeSeed, MailBackend, MessageRow, Queued, ThreadRow};
use gpui_kit::*;

use crate::app::{MailApp, MailAppEvent, UndoFn};
use crate::i18n::{t, t_args};
use crate::logic::bulk_toast;

type Call = Box<dyn FnOnce(Arc<dyn MailBackend>, i64) -> anyhow::Result<Queued> + Send>;

impl MailApp {
    fn labels_of(&self, thread_id: &str) -> Option<Vec<String>> {
        self.threads.iter().find(|r| r.id == thread_id).map(|r| r.label_ids.clone())
    }

    /// The label the current view would drop on a move (never the synthetic ALL/ARCHIVE views).
    fn removable_view_label(&self) -> Option<String> {
        match &self.view {
            View::Inbox => Some("INBOX".into()),
            View::Label { label_id, .. } if label_id != "ALL" && label_id != "ARCHIVE" => Some(label_id.clone()),
            _ => None,
        }
    }

    fn undo_failed_toast(this: &mut MailApp, cx: &mut Context<MailApp>) {
        this.toast(t("toast.undoFailed"), cx);
    }

    /// Offers to undo a label mutation by applying its inverse; a no-op inverse shows the message only.
    fn offer_label_undo(&mut self, message: String, thread_id: &str, before: &[String], applied: LabelDelta, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        let inverse = inverse_delta(before, &applied);
        if is_empty_delta(&inverse) {
            self.toast(message, cx);
            return;
        }
        let id = thread_id.to_string();
        let undo: UndoFn = Box::new(move |this, cx| {
            this.run_bg(
                cx,
                move |b| b.set_thread_labels(account, &id, &inverse.add, &inverse.remove),
                |this, r, cx| {
                    if r.is_err() {
                        Self::undo_failed_toast(this, cx);
                    }
                },
            );
        });
        self.toast_with_undo(message, undo, cx);
    }

    /// Drops a thread from the list right away while its Gmail call runs; failure restores the row.
    fn optimistic_remove(&mut self, thread_id: &str, err_key: &'static str, call: Call, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        let Some(idx) = self.threads.iter().position(|t| t.id == thread_id) else { return };
        let row = self.threads[idx].clone();
        if self.open_thread_id.as_deref() == Some(thread_id) {
            self.close_thread(cx);
        }
        self.removing.insert(thread_id.to_string());
        self.schedule_row_removal(thread_id.to_string(), cx);
        let id = thread_id.to_string();
        self.run_bg(
            cx,
            move |b| call(b, account),
            move |this, result, cx| {
                if this.active != Some(account) {
                    return;
                }
                match result {
                    Ok(q) if q.queued => this.toast(t("toast.queuedOffline"), cx),
                    Ok(_) => {}
                    Err(_) => {
                        this.removing.remove(&id);
                        if !this.threads.iter().any(|t| t.id == id) {
                            let at = idx.min(this.threads.len());
                            this.threads.insert(at, row);
                            this.rebuild_rows();
                        }
                        this.toast(t(err_key), cx);
                        cx.notify();
                    }
                }
            },
        );
        cx.notify();
    }

    /// Patches the row (and the open reader) now; failure restores the pre-patch state.
    fn optimistic_patch(
        &mut self,
        thread_id: &str,
        patch: impl Fn(&mut ThreadRow) + Clone + 'static,
        err_key: &'static str,
        call: Call,
        cx: &mut Context<Self>,
    ) {
        let Some(account) = self.active else { return };
        let prev = self.threads.iter().find(|t| t.id == thread_id).cloned();
        self.patch_row(thread_id, patch.clone());
        let p = patch.clone();
        self.reader.update(cx, |r, cx| r.patch_thread(thread_id, &p, cx));
        let id = thread_id.to_string();
        self.run_bg(
            cx,
            move |b| call(b, account),
            move |this, result, cx| match result {
                Ok(q) if q.queued => this.toast(t("toast.queuedOffline"), cx),
                Ok(_) => {}
                Err(_) => {
                    if let Some(prev) = prev {
                        let restore = prev.clone();
                        this.patch_row(&id, move |t| *t = restore.clone());
                        this.reader.update(cx, |r, cx| r.replace_thread(prev, cx));
                    }
                    this.toast(t(err_key), cx);
                    cx.notify();
                }
            },
        );
        cx.notify();
    }

    // --- single-thread actions ------------------------------------------------------------------

    pub fn archive_thread(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        if let Some(before) = self.labels_of(thread_id) {
            self.offer_label_undo(t("toast.archived"), thread_id, &before, LabelDelta { add: vec![], remove: vec!["INBOX".into()] }, cx);
        }
        let id = thread_id.to_string();
        self.optimistic_remove(thread_id, "toast.archiveFailed", Box::new(move |b, a| b.archive_thread(a, &id)), cx);
    }

    /// Trash has no invertible label delta: undo is untrash plus a re-fetch.
    pub fn trash_thread(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        if let Some(account) = self.active {
            let id = thread_id.to_string();
            self.toast_with_undo(
                t("toast.trashed"),
                Box::new(move |this, cx| {
                    this.run_bg(cx, move |b| b.untrash_thread(account, &id), |this, r, cx| {
                        if r.is_err() {
                            Self::undo_failed_toast(this, cx);
                        }
                    });
                }),
                cx,
            );
        }
        let id = thread_id.to_string();
        self.optimistic_remove(thread_id, "toast.trashFailed", Box::new(move |b, a| b.trash_thread(a, &id)), cx);
    }

    pub fn report_spam(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        match self.labels_of(thread_id) {
            Some(before) => self.offer_label_undo(
                t("toast.spam"),
                thread_id,
                &before,
                LabelDelta { add: vec!["SPAM".into()], remove: vec!["INBOX".into()] },
                cx,
            ),
            None => self.toast(t("toast.spam"), cx),
        }
        let id = thread_id.to_string();
        self.optimistic_remove(thread_id, "toast.spamFailed", Box::new(move |b, a| b.report_spam(a, &id)), cx);
    }

    pub fn mute_thread(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        match self.labels_of(thread_id) {
            Some(before) => self.offer_label_undo(
                t("toast.muted"),
                thread_id,
                &before,
                LabelDelta { add: vec!["MUTE".into()], remove: vec!["INBOX".into()] },
                cx,
            ),
            None => self.toast(t("toast.muted"), cx),
        }
        let id = thread_id.to_string();
        self.optimistic_remove(thread_id, "toast.muteFailed", Box::new(move |b, a| b.mute_thread(a, &id)), cx);
    }

    /// `+`/`-` set an absolute state (Gmail semantics), not a toggle.
    pub fn set_important(&mut self, thread_id: &str, important: bool, cx: &mut Context<Self>) {
        let message = t(if important { "toast.important" } else { "toast.notImportant" });
        let delta = if important {
            LabelDelta { add: vec!["IMPORTANT".into()], remove: vec![] }
        } else {
            LabelDelta { add: vec![], remove: vec!["IMPORTANT".into()] }
        };
        match self.labels_of(thread_id) {
            Some(before) => self.offer_label_undo(message, thread_id, &before, delta, cx),
            None => self.toast(message, cx),
        }
        let id = thread_id.to_string();
        self.optimistic_patch(
            thread_id,
            move |r| {
                r.label_ids.retain(|l| l != "IMPORTANT");
                if important {
                    r.label_ids.push("IMPORTANT".into());
                }
            },
            "toast.importantFailed",
            Box::new(move |b, a| b.set_thread_important(a, &id, important)),
            cx,
        );
    }

    /// Flips read state of a row (hover button); the undo restores the previous state.
    pub fn toggle_read(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        let Some(unread) = self.threads.iter().find(|t| t.id == thread_id).map(|t| t.unread) else { return };
        self.set_read(thread_id, unread, unread, cx);
    }

    /// Explicit read state (shortcut target), with an Undo toast.
    pub fn set_read(&mut self, thread_id: &str, read: bool, was_unread: bool, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        let undo_id = thread_id.to_string();
        self.toast_with_undo(
            t(if read { "toast.markedRead" } else { "toast.markedUnread" }),
            Box::new(move |this, cx| {
                this.run_bg(cx, move |b| b.set_thread_read(account, &undo_id, !was_unread), |this, r, cx| {
                    if r.is_err() {
                        Self::undo_failed_toast(this, cx);
                    }
                });
            }),
            cx,
        );
        let id = thread_id.to_string();
        self.optimistic_patch(
            thread_id,
            move |r| r.unread = !read,
            "toast.readFailed",
            Box::new(move |b, a| b.set_thread_read(a, &id, read)),
            cx,
        );
    }

    pub fn toggle_star(&mut self, thread: &ThreadRow, cx: &mut Context<Self>) {
        let will_star = !thread.label_ids.iter().any(|l| l == "STARRED");
        let delta = if will_star {
            LabelDelta { add: vec!["STARRED".into()], remove: vec![] }
        } else {
            LabelDelta { add: vec![], remove: vec!["STARRED".into()] }
        };
        self.offer_label_undo(t(if will_star { "toast.starred" } else { "toast.unstarred" }), &thread.id, &thread.label_ids, delta, cx);
        let id = thread.id.clone();
        self.optimistic_patch(
            &thread.id,
            move |r| {
                r.label_ids.retain(|l| l != "STARRED");
                if will_star {
                    r.label_ids.push("STARRED".into());
                }
            },
            "toast.starFailed",
            Box::new(move |b, a| b.set_thread_starred(a, &id, will_star)),
            cx,
        );
    }

    /// Adds/removes labels on a thread (labels menu, context menu), with an inverse-delta Undo.
    pub fn set_thread_labels(&mut self, thread_id: &str, add: Vec<String>, remove: Vec<String>, cx: &mut Context<Self>) {
        let before = self
            .reader
            .read(cx)
            .thread_labels(thread_id)
            .or_else(|| self.labels_of(thread_id));
        if let Some(before) = before {
            self.offer_label_undo(t("toast.labelsChanged"), thread_id, &before, LabelDelta { add: add.clone(), remove: remove.clone() }, cx);
        }
        let id = thread_id.to_string();
        let (a2, r2) = (add.clone(), remove.clone());
        self.optimistic_patch(
            thread_id,
            move |r| {
                r.label_ids.retain(|l| !r2.contains(l));
                for l in &a2 {
                    if !r.label_ids.contains(l) {
                        r.label_ids.push(l.clone());
                    }
                }
            },
            "toast.labelFailed",
            Box::new(move |b, a| b.set_thread_labels(a, &id, &add, &remove)),
            cx,
        );
    }

    /// Move-to / drop on a label: spam goes through the dedicated action, Trash through the trash
    /// endpoint (undo = untrash), everything else through `move_thread`, removing the current view's
    /// label. Any move takes the thread out of the current view, so the reader closes.
    pub fn move_thread(&mut self, thread_id: &str, target_id: &str, target_name: &str, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        let message = t_args("toast.movedTo", &[("name", target_name)]);
        let remove = self.removable_view_label();
        let is_spam = target_id == "SPAM";
        match self.labels_of(thread_id) {
            None => self.toast(message, cx),
            Some(before) if is_spam => self.offer_label_undo(
                message,
                thread_id,
                &before,
                LabelDelta { add: vec!["SPAM".into()], remove: vec!["INBOX".into()] },
                cx,
            ),
            Some(_) if target_id == "TRASH" => {
                let id = thread_id.to_string();
                self.toast_with_undo(
                    message,
                    Box::new(move |this, cx| {
                        this.run_bg(cx, move |b| b.untrash_thread(account, &id), |this, r, cx| {
                            if r.is_err() {
                                Self::undo_failed_toast(this, cx);
                            }
                        });
                    }),
                    cx,
                );
            }
            Some(before) => self.offer_label_undo(
                message,
                thread_id,
                &before,
                LabelDelta { add: vec![target_id.to_string()], remove: remove.iter().cloned().collect() },
                cx,
            ),
        }
        let (id, target) = (thread_id.to_string(), target_id.to_string());
        let call: Call = if is_spam {
            Box::new(move |b, a| b.report_spam(a, &id))
        } else {
            Box::new(move |b, a| b.move_thread(a, &id, &target, remove.as_deref()))
        };
        self.optimistic_remove(thread_id, "toast.moveFailed", call, cx);
    }

    pub fn snooze_thread(&mut self, thread_id: &str, wake_at: i64, cx: &mut Context<Self>) {
        let id = thread_id.to_string();
        self.optimistic_remove(
            thread_id,
            "toast.snoozeFailed",
            Box::new(move |b, a| b.snooze_thread(a, &id, wake_at).map(|()| Queued::default())),
            cx,
        );
    }

    pub fn unsnooze_thread(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        // The snoozed list is a separate collection: drop the entry optimistically, restore on failure.
        let before = self.snoozed.clone();
        self.snoozed.retain(|s| s.thread.id != thread_id);
        let id = thread_id.to_string();
        self.run_bg(
            cx,
            move |b| b.unsnooze_thread(account, &id),
            move |this, r, cx| {
                if r.is_err() {
                    this.snoozed = before;
                    this.toast(t("toast.unsnoozeFailed"), cx);
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    // --- bulk ---------------------------------------------------------------------------------------

    /// Runs `action` over the selection. Mark-read patches rows in place; archive/trash remove them.
    pub fn bulk_action(&mut self, action: BulkAction, cx: &mut Context<Self>) {
        let ids = self.selected_thread_ids();
        let Some(account) = self.active else { return };
        if ids.is_empty() {
            return;
        }
        let total = ids.len();
        let snapshot = self.threads.clone();
        let id_set: std::collections::HashSet<String> = ids.iter().cloned().collect();
        self.sel = Default::default();
        if action == BulkAction::MarkRead {
            for t in self.threads.iter_mut().filter(|t| id_set.contains(&t.id)) {
                t.unread = false;
            }
        } else {
            if self.open_thread_id.as_ref().is_some_and(|o| id_set.contains(o)) {
                self.close_thread(cx);
            }
            for id in &ids {
                self.removing.insert(id.clone());
                self.schedule_row_removal(id.clone(), cx);
            }
        }
        let call_ids = ids.clone();
        self.run_bg(
            cx,
            move |b| b.bulk_modify(account, &call_ids, action),
            move |this, result, cx| {
                match result {
                    Ok(r) => this.toast(bulk_toast(action, r.ok.len(), total), cx),
                    Err(_) => {
                        for id in &ids {
                            this.removing.remove(id);
                        }
                        if this.active == Some(account) {
                            this.threads = snapshot;
                            this.rebuild_rows();
                        }
                        this.toast(t("toast.bulkFailed"), cx);
                    }
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    // --- reply / forward / compose ------------------------------------------------------------------

    fn emit_compose(&mut self, account_id: i64, seed: ComposeSeed, cx: &mut Context<Self>) {
        cx.emit(MailAppEvent::Compose { account_id, seed });
    }

    /// A blank new message for the active account.
    pub fn compose_new(&mut self, cx: &mut Context<Self>) {
        if let Some(account) = self.active {
            self.emit_compose(account, ComposeSeed::default(), cx);
        }
    }

    /// Reply (or reply-all) to `msg` of the open thread.
    pub fn reply(&mut self, msg: &MessageRow, all: bool, cx: &mut Context<Self>) {
        let (Some(account), Some(thread)) = (self.active, self.reader.read(cx).thread().cloned()) else { return };
        self.reply_to(account, msg.clone(), thread, all, cx);
    }

    /// Reply from any list row: loads the thread and answers its latest message.
    pub fn reply_thread(&mut self, thread_id: &str, all: bool, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        let id = thread_id.to_string();
        self.run_bg(
            cx,
            move |b| b.open_thread(account, &id),
            move |this, r, cx| {
                match r {
                    Ok(opened) => {
                        if let Some(last) = opened.messages.last().cloned() {
                            this.reply_to(account, last, opened.thread, all, cx);
                        }
                    }
                    Err(e) => this.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx),
                };
            },
        );
    }

    fn reply_to(&mut self, account: i64, msg: MessageRow, thread: ThreadRow, all: bool, cx: &mut Context<Self>) {
        let self_email = self.accounts.iter().find(|a| a.id == account).map(|a| a.email.clone()).unwrap_or_default();
        self.run_bg(
            cx,
            move |b| b.get_send_as_cache(account).unwrap_or_default(),
            move |this, aliases, cx| {
                let r = reply_draft(&msg, &thread, &self_email, all, &aliases);
                let some = |s: String| (!s.is_empty()).then_some(s);
                let seed = ComposeSeed {
                    from: some(r.from),
                    to: some(r.to),
                    cc: some(r.cc),
                    subject: some(r.subject),
                    thread_id: some(r.thread_id),
                    in_reply_to: some(r.in_reply_to),
                    references: some(r.references),
                    ..ComposeSeed::default()
                };
                this.emit_compose(account, seed, cx);
            },
        );
    }

    pub fn forward(&mut self, msg: &MessageRow, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        let msg = msg.clone();
        self.run_bg(
            cx,
            move |b| forward_with_attachments(b.as_ref(), account, &msg),
            move |this, result, cx| match result {
                Ok(seed) => this.emit_compose(account, seed, cx),
                Err(e) => this.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx),
            },
        );
    }

    /// Forward from any list row: loads the thread and forwards its latest message.
    pub fn forward_thread(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        let id = thread_id.to_string();
        self.run_bg(
            cx,
            move |b| -> anyhow::Result<Option<ComposeSeed>> {
                let opened = b.open_thread(account, &id)?;
                opened.messages.last().map(|m| forward_with_attachments(b.as_ref(), account, m)).transpose()
            },
            move |this, result, cx| match result {
                Ok(Some(seed)) => this.emit_compose(account, seed, cx),
                Ok(None) => {}
                Err(e) => this.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx),
            },
        );
    }

    /// Opens a stored draft in the composer.
    pub fn open_draft(&mut self, draft: &gn_core::DraftRow, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        let mut seed = gn_core::reply::payload_to_seed(&draft.payload);
        seed.draft_id = Some(draft.draft_id.clone());
        self.emit_compose(account, seed, cx);
    }

    /// Deletes a draft (Gmail's draft delete is permanent; the caller confirms first).
    pub fn discard_draft(&mut self, draft_id: &str, cx: &mut Context<Self>) {
        let Some(account) = self.active else { return };
        let id = draft_id.to_string();
        self.drafts.retain(|d| d.draft_id != draft_id);
        self.run_bg(
            cx,
            move |b| b.discard_draft(account, &id),
            |this, r, cx| match r {
                Ok(()) => this.toast(t("drafts.deleted"), cx),
                Err(e) => this.toast(t_args("error.action", &[("error", &format!("{e:#}"))]), cx),
            },
        );
        cx.notify();
    }
}

/// The forward seed with the original message's attachments fetched and base64-encoded.
fn forward_with_attachments(backend: &dyn MailBackend, account: i64, msg: &MessageRow) -> anyhow::Result<ComposeSeed> {
    use base64::Engine as _;
    let mut attachments = Vec::with_capacity(msg.attachments.len());
    for a in &msg.attachments {
        let bytes = backend.get_attachment(account, &msg.id, &a.attachment_id)?;
        attachments.push(ComposeAttachment {
            filename: a.filename.clone(),
            mime_type: a.mime_type.clone(),
            content_base64: base64::engine::general_purpose::STANDARD.encode(bytes),
        });
    }
    Ok(ComposeSeed { attachments: Some(attachments), ..forward_seed(msg) })
}
