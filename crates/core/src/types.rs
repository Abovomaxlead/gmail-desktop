//! Central domain types exchanged between the store, the sync engine, the
//! backend facade and the UI. Field names serialise in camelCase so JSON that
//! the Electron build persisted (outbox payloads, drafts, settings) stays readable.

use serde::{Deserialize, Serialize};

use crate::sound::NotifySoundId;

/// Page size for offset pagination over thread listings.
pub const THREADS_PAGE_SIZE: u32 = 50;

/// Fixed width (px) of the left app rail.
pub const RAIL_WIDTH: f32 = 68.0;

/// The app rail's top-level panes. `Mail` is the native client; the others are
/// embedded Google web apps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Pane {
    #[default]
    Mail,
    Chat,
    Meet,
    Calendar,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ThreadPage {
    pub threads: Vec<ThreadRow>,
    pub total: u32,
}

/// The page a paginated view should show given the `total` the store just
/// reported: the same page if its offset still lands inside `total`, else the
/// last non-empty page, or 0 when empty. Idempotent.
pub fn clamp_page(page: i64, total: u32, page_size: u32) -> u32 {
    if total == 0 || page_size == 0 {
        return 0;
    }
    let last = total.div_ceil(page_size) - 1;
    let p = page.max(0) as u32;
    p.min(last)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    Connected,
    ReconnectNeeded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountRow {
    pub id: i64,
    pub email: String,
    pub connection_state: ConnectionState,
    pub notifications_muted: bool,
    /// Per-account avatar colour override; `None` = default accent.
    pub color: Option<String>,
    /// Excludes the account from the aggregate badge when false.
    pub badge_enabled: bool,
    pub notify_sound: NotifySoundId,
}

/// Outcome of a targeted account reconnect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum ReconnectResult {
    Ok { email: String },
    /// Signed in as a different address than the one that needed reconnecting; nothing written.
    WrongAccount { expected: String, actual: String },
    UnknownAccount,
    /// `message` is machine output interpolated into a localised template.
    Failed { message: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StoreScope {
    Accounts,
    Threads,
    Outbox,
    Sync,
    Labels,
    Transfers,
    Drafts,
    Snoozes,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreChangedEvent {
    pub scope: StoreScope,
    pub account_id: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LabelType {
    System,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum LabelListVisibility {
    #[default]
    #[serde(rename = "labelShow")]
    Show,
    #[serde(rename = "labelShowIfUnread")]
    ShowIfUnread,
    #[serde(rename = "labelHide")]
    Hide,
}

impl LabelListVisibility {
    pub fn as_api_str(self) -> &'static str {
        match self {
            Self::Show => "labelShow",
            Self::ShowIfUnread => "labelShowIfUnread",
            Self::Hide => "labelHide",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MessageListVisibility {
    #[default]
    Show,
    Hide,
}

impl MessageListVisibility {
    pub fn as_api_str(self) -> &'static str {
        match self {
            Self::Show => "show",
            Self::Hide => "hide",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelRow {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: LabelType,
    pub color: Option<String>,
    pub count: u32,
    pub unread_count: u32,
    pub label_list_visibility: LabelListVisibility,
    pub message_list_visibility: MessageListVisibility,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentMeta {
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub attachment_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageRow {
    pub id: String,
    pub thread_id: String,
    pub from: String,
    pub to: String,
    pub cc: String,
    pub subject: String,
    /// Epoch milliseconds (Gmail internalDate).
    pub date: i64,
    pub header_date: Option<i64>,
    pub message_id_header: String,
    pub references_header: String,
    pub body_html: Option<String>,
    pub body_text: Option<String>,
    pub attachments: Vec<AttachmentMeta>,
    pub label_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadRow {
    pub id: String,
    pub snippet: String,
    pub subject: String,
    pub participants: String,
    /// Epoch milliseconds.
    pub last_message_at: i64,
    pub unread: bool,
    pub label_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnoozedThread {
    #[serde(flatten)]
    pub thread: ThreadRow,
    pub wake_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenedThread {
    pub thread: ThreadRow,
    pub messages: Vec<MessageRow>,
}

/// Per-view thread counts for the sidebar. `inbox` is an UNREAD count; every
/// other view is a total thread count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ViewCounts {
    pub inbox: u32,
    pub starred: u32,
    pub important: u32,
    pub snoozed: u32,
    pub sent: u32,
    pub drafts: u32,
    pub archive: u32,
    pub spam: u32,
    pub trash: u32,
    pub allmail: u32,
    pub social: u32,
    pub updates: u32,
    pub forums: u32,
    pub promotions: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposeAttachment {
    pub filename: String,
    pub mime_type: String,
    pub content_base64: String,
}

/// What a composer opens with (new mail, reply, forward, mailto, draft).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ComposeSeed {
    /// Bare From address; `None` = the account's default alias.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bcc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<ComposeAttachment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_reply_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub references: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft_id: Option<String>,
    /// Labels chosen in the composer, applied after the send is confirmed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ComposePayload {
    pub from: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub text: String,
    pub html: String,
    pub attachments: Vec<ComposeAttachment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_reply_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub references: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftRow {
    pub draft_id: String,
    pub payload: ComposePayload,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposeTemplate {
    pub id: i64,
    pub name: String,
    pub html: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutboxState {
    Pending,
    Sending,
    Sent,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboxRow {
    pub id: i64,
    pub account_id: i64,
    pub payload: ComposePayload,
    pub state: OutboxState,
    pub attempts: u32,
    pub next_attempt_at: i64,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BulkAction {
    Archive,
    Trash,
    MarkRead,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkFailure {
    pub thread_id: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BulkModifyResult {
    pub ok: Vec<String>,
    pub failed: Vec<BulkFailure>,
}

/// What a thread mutation reports: `queued` means applied locally but not yet
/// accepted by Gmail (offline / throttled); the sync loop replays it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Queued {
    pub queued: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferKind {
    /// Import the source message into the target account under `target_label_id`.
    Copy,
    /// Only add `target_label_id` to a copy that already lives in the target account.
    Label,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferState {
    Pending,
    Copying,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferRow {
    pub id: i64,
    pub source_account_id: i64,
    pub target_account_id: i64,
    pub message_id: String,
    pub thread_subject: String,
    pub target_label_id: String,
    pub unread: bool,
    pub kind: TransferKind,
    pub target_message_id: Option<String>,
    pub state: TransferState,
    pub attempts: u32,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LabelCopyPreview {
    pub total: u32,
    pub to_import: u32,
    pub to_apply: u32,
    pub skipped: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub backfill_done: bool,
    pub pending_actions: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RemoteSearchResult {
    pub threads: Vec<ThreadRow>,
    /// More matches exist than one search is willing to fetch.
    pub capped: bool,
}

/// A Drive file for the compose "insert from Drive" picker. Read-only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveFile {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub modified_time: String,
    pub web_view_link: String,
    pub icon_link: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parents: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VacationSettings {
    pub enabled: bool,
    pub subject: String,
    pub body_plain_text: String,
    pub restrict_to_contacts: bool,
    /// Epoch ms; `None` = no first-day bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time: Option<i64>,
    /// Epoch ms; `None` = no last-day bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FilterCriteria {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub negated_query: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_attachment: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FilterActions {
    pub add_label_ids: Vec<String>,
    pub remove_label_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct FilterSpec {
    pub criteria: FilterCriteria,
    pub actions: FilterActions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterRow {
    pub id: String,
    pub criteria: FilterCriteria,
    pub actions: FilterActions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AutoForwardingStatus {
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disposition: Option<String>,
}

/// Recipient autocomplete suggestion derived from locally synced mail headers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactSuggestion {
    pub email: String,
    pub name: Option<String>,
    pub count: u32,
    pub last_used_at: i64,
    pub photo_url: Option<String>,
}

/// One organisation-directory hit from the People API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryPerson {
    pub name: Option<String>,
    pub email: String,
    pub photo_url: Option<String>,
}

/// A half-open time range in epoch milliseconds: [start, end).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Interval {
    pub start: i64,
    pub end: i64,
}

/// Raw image bytes of a fetched avatar, ready for the UI to decode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvatarImage {
    pub mime_type: String,
    pub bytes: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_page_keeps_valid_page_and_clamps_overflow() {
        assert_eq!(clamp_page(0, 0, 50), 0);
        assert_eq!(clamp_page(1, 120, 50), 1);
        assert_eq!(clamp_page(3, 120, 50), 2);
        assert_eq!(clamp_page(-1, 120, 50), 0);
        assert_eq!(clamp_page(2, 100, 50), 1);
    }

    #[test]
    fn reconnect_result_round_trips() {
        let r = ReconnectResult::WrongAccount { expected: "a@x".into(), actual: "b@x".into() };
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(json, r#"{"reason":"wrong_account","expected":"a@x","actual":"b@x"}"#);
        assert_eq!(serde_json::from_str::<ReconnectResult>(&json).unwrap(), r);
    }
}
