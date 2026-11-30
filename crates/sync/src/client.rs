//! The slice of the Gmail REST API the sync engine uses, as one trait. The
//! production implementation forwards to [`GmailClient`]; every method has a
//! default body that fails with "not implemented", so a test fake only has to
//! implement the calls the code under test makes (the Rust counterpart of the
//! narrow `ThreadActor` / `DeltaClient` / `TransferClient` interfaces the
//! TypeScript tests stub).

use gn_google::GoogleResult;
use gn_google::error::GoogleError;
use gn_google::gmail::GmailClient;
use gn_google::gmail::api_types::{
    GmailApiDraft, GmailApiLabel, GmailApiThread, GmailDraftStub, GmailHistoryResponse, GmailLabelBody,
    GmailLabelPatch, GmailProfile, GmailThreadStub,
};
use gn_google::gmail::client::{MessageListOptions, MessageStubPage, ThreadListOptions, ThreadStubPage};

fn unimplemented_call<T>(name: &str) -> GoogleResult<T> {
    Err(GoogleError::other(format!("GmailApi::{name} is not implemented by this client")))
}

macro_rules! api {
    ($( $(#[$m:meta])* fn $name:ident(&self $(, $arg:ident : $ty:ty)*) -> $ret:ty; )+) => {
        pub trait GmailApi: Send + Sync {
            $( $(#[$m])* fn $name(&self $(, $arg: $ty)*) -> GoogleResult<$ret> { $(let _ = $arg;)* unimplemented_call(stringify!($name)) } )+
        }

        impl GmailApi for GmailClient {
            $( fn $name(&self $(, $arg: $ty)*) -> GoogleResult<$ret> { GmailClient::$name(self $(, $arg)*) } )+
        }
    };
}

api! {
    fn get_profile(&self) -> GmailProfile;
    fn list_history(&self, start_history_id: &str, page_token: Option<&str>) -> GmailHistoryResponse;
    fn list_inbox_threads(&self, max_results: u32) -> Vec<GmailThreadStub>;
    fn list_thread_stubs(&self, opts: &ThreadListOptions) -> ThreadStubPage;
    fn list_message_stubs(&self, opts: &MessageListOptions) -> MessageStubPage;
    fn get_thread_metadata(&self, id: &str) -> GmailApiThread;
    fn get_thread_full(&self, id: &str) -> GmailApiThread;
    fn modify_thread(&self, id: &str, add_label_ids: &[String], remove_label_ids: &[String]) -> ();
    fn trash_thread(&self, id: &str) -> ();
    fn untrash_thread(&self, id: &str) -> ();
    fn list_labels(&self) -> Vec<GmailApiLabel>;
    fn create_label(&self, body: &GmailLabelBody) -> GmailApiLabel;
    fn update_label(&self, id: &str, body: &GmailLabelPatch) -> GmailApiLabel;
    fn delete_label(&self, id: &str) -> ();
    fn list_drafts(&self) -> Vec<GmailDraftStub>;
    fn get_draft(&self, id: &str) -> GmailApiDraft;
    fn create_draft(&self, raw: &str, thread_id: Option<&str>) -> String;
    fn update_draft(&self, id: &str, raw: &str, thread_id: Option<&str>) -> String;
    fn delete_draft(&self, id: &str) -> ();
    fn send_message(&self, raw: &str, thread_id: Option<&str>) -> String;
    fn modify_message(&self, id: &str, add_label_ids: &[String], remove_label_ids: &[String]) -> ();
    fn get_message_raw(&self, id: &str) -> String;
    fn insert_message(&self, raw: &str, label_ids: &[String]) -> String;
    fn get_rfc822_message_id(&self, id: &str) -> Option<String>;
    fn find_message_id_by_rfc822(&self, rfc822_message_id: &str) -> Option<String>;
    fn get_attachment_bytes(&self, message_id: &str, attachment_id: &str) -> Vec<u8>;
}
