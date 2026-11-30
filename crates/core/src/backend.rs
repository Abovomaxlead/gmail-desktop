//! The contract between the UI and the backend (the Rust successor of the
//! Electron IPC bridge). Every method is blocking: it may hit SQLite or the
//! network, so the UI calls it from a background task, never the main thread.
//! Pushed events arrive on the channel returned by [`MailBackend::subscribe`].

use std::collections::BTreeMap;

use anyhow::Result;
use crossbeam_channel::Receiver;

use crate::scope::{SettingsOutcome, SettingsScopeState};
use crate::send_as::SendAsAlias;
use crate::settings::{InboxType, Settings};
use crate::sound::NotifySoundId;
use crate::types::*;

/// Something the backend tells the UI without being asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendEvent {
    /// Data in `scope` changed; views showing it should reload.
    StoreChanged(StoreChangedEvent),
    /// A notification was clicked: show this thread.
    OpenThread { account_id: i64, thread_id: String },
    /// A fresh-mail notification fired for an account with this sound.
    NotificationSound(NotifySoundId),
    /// A `mailto:` link arrived (first launch or a second instance): open a composer.
    MailtoSeed(Box<ComposeSeed>),
    /// A cross-account copy finished.
    TransferDone { subject: String, target_email: String },
    /// A notification was clicked while `notif_click = focus`: just raise the window.
    FocusWindow,
}

pub trait MailBackend: Send + Sync + 'static {
    /// A fresh receiver of pushed events. Each call gets its own stream.
    fn subscribe(&self) -> Receiver<BackendEvent>;

    // --- accounts ---
    fn list_accounts(&self) -> Result<Vec<AccountRow>>;
    /// Runs the browser OAuth consent flow and stores the new account.
    fn add_account(&self) -> Result<AccountRow>;
    /// Re-runs consent for one account (login hint + verified address).
    fn reconnect_account(&self, account_id: i64) -> Result<ReconnectResult>;
    fn remove_account(&self, account_id: i64) -> Result<()>;
    fn reorder_accounts(&self, ordered_ids: &[i64]) -> Result<()>;
    fn set_muted(&self, account_id: i64, muted: bool) -> Result<()>;
    fn set_account_color(&self, account_id: i64, color: Option<String>) -> Result<()>;
    fn set_account_badge_enabled(&self, account_id: i64, enabled: bool) -> Result<()>;
    fn set_notify_sound(&self, account_id: i64, sound: NotifySoundId) -> Result<()>;

    // --- thread listing & reading ---
    fn refresh_inbox(&self, account_id: i64) -> Result<()>;
    fn list_threads(&self, account_id: i64, offset: u32, limit: Option<u32>, sort: InboxType) -> Result<ThreadPage>;
    fn list_labels(&self, account_id: i64) -> Result<Vec<LabelRow>>;
    /// `label_id` is a Gmail label id or a synthetic view key (e.g. `SNOOZED`, `ARCHIVE`, `ALL`).
    fn list_threads_by_label(&self, account_id: i64, label_id: &str, offset: u32, limit: Option<u32>) -> Result<ThreadPage>;
    fn refresh_label(&self, account_id: i64, label_id: &str) -> Result<()>;
    fn search_local(&self, account_id: i64, query: &str, limit: Option<u32>) -> Result<Vec<ThreadRow>>;
    fn search_remote(&self, account_id: i64, query: &str) -> Result<RemoteSearchResult>;
    /// Returns the thread with full message bodies, fetching from Gmail when not cached.
    fn open_thread(&self, account_id: i64, thread_id: &str) -> Result<OpenedThread>;
    /// Raw attachment bytes.
    fn get_attachment(&self, account_id: i64, message_id: &str, attachment_id: &str) -> Result<Vec<u8>>;
    fn is_image_allowed(&self, account_id: i64, sender_email: &str) -> Result<bool>;
    fn allow_images(&self, account_id: i64, sender_email: &str) -> Result<()>;
    /// Fetches a remote image (mail body `<img>`), for the native HTML renderer.
    fn fetch_remote_image(&self, url: &str) -> Result<AvatarImage>;

    // --- thread mutations ---
    fn archive_thread(&self, account_id: i64, thread_id: &str) -> Result<Queued>;
    fn trash_thread(&self, account_id: i64, thread_id: &str) -> Result<Queued>;
    /// Undo of trash: Gmail untrash, then the thread is re-read into the store.
    fn untrash_thread(&self, account_id: i64, thread_id: &str) -> Result<()>;
    fn set_thread_read(&self, account_id: i64, thread_id: &str, read: bool) -> Result<Queued>;
    fn bulk_modify(&self, account_id: i64, thread_ids: &[String], action: BulkAction) -> Result<BulkModifyResult>;
    fn set_thread_labels(&self, account_id: i64, thread_id: &str, add: &[String], remove: &[String]) -> Result<Queued>;
    fn set_thread_starred(&self, account_id: i64, thread_id: &str, starred: bool) -> Result<Queued>;
    fn report_spam(&self, account_id: i64, thread_id: &str) -> Result<Queued>;
    fn mute_thread(&self, account_id: i64, thread_id: &str) -> Result<Queued>;
    fn set_thread_important(&self, account_id: i64, thread_id: &str, important: bool) -> Result<Queued>;
    fn move_thread(&self, account_id: i64, thread_id: &str, target: &str, remove_label: Option<&str>) -> Result<Queued>;
    fn snooze_thread(&self, account_id: i64, thread_id: &str, wake_at: i64) -> Result<()>;
    fn unsnooze_thread(&self, account_id: i64, thread_id: &str) -> Result<()>;
    fn list_snoozed(&self, account_id: i64) -> Result<Vec<SnoozedThread>>;

    // --- labels ---
    fn create_label(&self, account_id: i64, name: &str, color_bg: Option<&str>, color_text: Option<&str>) -> Result<()>;
    fn update_label(&self, account_id: i64, label_id: &str, name: &str, color_bg: Option<&str>, color_text: Option<&str>) -> Result<()>;
    fn update_label_visibility(&self, account_id: i64, label_id: &str, list: LabelListVisibility, message: MessageListVisibility) -> Result<()>;
    fn delete_label(&self, account_id: i64, label_id: &str) -> Result<()>;

    // --- contacts ---
    fn suggest_contacts(&self, account_id: i64, query: &str) -> Result<Vec<ContactSuggestion>>;
    /// Never fails on Google errors: degrades to an empty list.
    fn search_directory(&self, account_id: i64, query: &str) -> Result<Vec<DirectoryPerson>>;
    /// Fetches a directory photo; `None` when unavailable (UI shows initials).
    fn avatar_get(&self, account_id: i64, url: &str) -> Result<Option<AvatarImage>>;

    // --- compose, outbox, drafts, templates ---
    /// Enqueues into the outbox; it leaves after the undo-send window.
    fn send(&self, account_id: i64, payload: ComposePayload) -> Result<()>;
    fn list_outbox(&self, account_id: i64) -> Result<Vec<OutboxRow>>;
    fn retry_outbox(&self, account_id: i64, id: i64) -> Result<()>;
    /// Undo send: returns the payload when the message had not left yet.
    fn cancel_outbox(&self, account_id: i64, id: i64) -> Result<Option<ComposePayload>>;
    fn discard_outbox(&self, account_id: i64, id: i64) -> Result<()>;
    /// Returns the (possibly new) Gmail draft id.
    fn save_draft(&self, account_id: i64, draft_id: Option<&str>, payload: ComposePayload) -> Result<String>;
    fn list_drafts(&self, account_id: i64) -> Result<Vec<DraftRow>>;
    fn refresh_drafts(&self, account_id: i64) -> Result<()>;
    fn discard_draft(&self, account_id: i64, draft_id: &str) -> Result<()>;
    fn list_templates(&self) -> Result<Vec<ComposeTemplate>>;
    fn create_template(&self, name: &str, html: &str) -> Result<ComposeTemplate>;
    fn rename_template(&self, id: i64, name: &str) -> Result<()>;
    fn delete_template(&self, id: i64) -> Result<()>;

    // --- counts & sync ---
    /// Unread inbox count per account id.
    fn unread_counts(&self) -> Result<BTreeMap<i64, u32>>;
    fn view_counts(&self, account_id: i64) -> Result<ViewCounts>;
    fn sync_status(&self, account_id: i64) -> Result<SyncStatus>;
    /// Wakes the sync loop immediately.
    fn sync_now(&self) -> Result<()>;

    // --- cross-account transfers ---
    fn transfer_thread(&self, source_account_id: i64, thread_id: &str, target_account_id: i64) -> Result<()>;
    fn list_transfers(&self) -> Result<Vec<TransferRow>>;
    fn retry_transfer(&self, id: i64) -> Result<()>;
    fn discard_transfer(&self, id: i64) -> Result<()>;
    fn preview_label_copy(&self, source_account_id: i64, label_id: &str, target_account_id: i64) -> Result<LabelCopyPreview>;
    /// Returns how many transfer jobs were enqueued.
    fn start_label_copy(&self, source_account_id: i64, label_id: &str, label_name: &str, target_account_id: i64) -> Result<u32>;

    // --- app settings & OS integration ---
    fn get_settings(&self) -> Result<Settings>;
    /// Persists the whole settings object and applies side effects (autostart); returns what was stored.
    fn set_settings(&self, settings: Settings) -> Result<Settings>;
    fn is_default_mail_app(&self) -> Result<bool>;
    /// Registers the app as the `mailto:` handler; returns whether it now is.
    fn set_default_mail_app(&self) -> Result<bool>;

    // --- Gmail settings parity (server-first) ---
    fn gmail_settings_scope_state(&self, account_id: i64) -> Result<SettingsScopeState>;
    fn get_vacation(&self, account_id: i64) -> Result<SettingsOutcome<VacationSettings>>;
    fn set_vacation(&self, account_id: i64, v: VacationSettings) -> Result<SettingsOutcome<VacationSettings>>;
    fn get_signature(&self, account_id: i64) -> Result<SettingsOutcome<String>>;
    fn set_signature(&self, account_id: i64, html: &str) -> Result<SettingsOutcome<String>>;
    fn get_signature_cache(&self, account_id: i64) -> Result<Option<String>>;
    /// Refreshes from Gmail and rewrites the cache.
    fn list_send_as(&self, account_id: i64) -> Result<SettingsOutcome<Vec<SendAsAlias>>>;
    /// Instant/offline read the composer opens from.
    fn get_send_as_cache(&self, account_id: i64) -> Result<Vec<SendAsAlias>>;
    fn list_filters(&self, account_id: i64) -> Result<SettingsOutcome<Vec<FilterRow>>>;
    fn create_filter(&self, account_id: i64, spec: FilterSpec) -> Result<SettingsOutcome<FilterRow>>;
    fn delete_filter(&self, account_id: i64, id: &str) -> Result<SettingsOutcome<()>>;
    fn get_imap(&self, account_id: i64) -> Result<SettingsOutcome<bool>>;
    fn set_imap(&self, account_id: i64, enabled: bool) -> Result<SettingsOutcome<bool>>;
    fn get_pop(&self, account_id: i64) -> Result<SettingsOutcome<bool>>;
    fn set_pop(&self, account_id: i64, enabled: bool) -> Result<SettingsOutcome<bool>>;
    fn get_language(&self, account_id: i64) -> Result<SettingsOutcome<String>>;
    fn set_language(&self, account_id: i64, display_language: &str) -> Result<SettingsOutcome<String>>;
    fn get_auto_forwarding(&self, account_id: i64) -> Result<SettingsOutcome<AutoForwardingStatus>>;

    // --- Drive picker & calendar (read-only) ---
    fn drive_list_recent(&self, account_id: i64) -> Result<SettingsOutcome<Vec<DriveFile>>>;
    fn drive_search(&self, account_id: i64, query: &str) -> Result<SettingsOutcome<Vec<DriveFile>>>;
    fn drive_list_folder(&self, account_id: i64, parent_id: &str) -> Result<SettingsOutcome<Vec<DriveFile>>>;
    fn drive_list_shared_with_me(&self, account_id: i64) -> Result<SettingsOutcome<Vec<DriveFile>>>;
    fn drive_list_shared_drive_folders(&self, account_id: i64) -> Result<SettingsOutcome<Vec<DriveFile>>>;
    fn drive_list_in_drive(&self, account_id: i64, drive_id: &str, parent_id: Option<&str>) -> Result<SettingsOutcome<Vec<DriveFile>>>;
    fn calendar_open_slots(&self, account_id: i64) -> Result<SettingsOutcome<Vec<Interval>>>;
}
