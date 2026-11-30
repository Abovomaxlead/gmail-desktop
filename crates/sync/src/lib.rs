//! `gn-sync`: the Gmail Native sync engine, a port of `src/main/sync/*.ts` on
//! top of `gn-store` + `gn-google`. Every function is blocking and takes the
//! store, an account id, a Gmail client (`&dyn GmailApi`, so tests substitute a
//! fake) and a `notify` callback that tells the UI the data changed.
//!
//! * `delta` / `backfill` / `inbox` / `labels`: pulling mail down.
//! * `actions` / `bulk` / `offline_actions` / `snooze`: server-first mutations
//!   (Gmail accepts first, the store follows) and the offline replay queue.
//! * `drafts` / `sender`: draft lifecycle and the outbox drain.
//! * `search_remote` / `label_copy` / `transfer`: server-side search and the
//!   cross-account copy pipeline.
//! * `sync_loop`: the periodic orchestrator with its per-account guards.

pub mod actions;
pub mod backfill;
pub mod bulk;
pub mod client;
pub mod delta;
pub mod drafts;
pub mod inbox;
pub mod label_copy;
pub mod labels;
pub mod offline_actions;
pub mod search_remote;
pub mod sender;
pub mod snooze;
pub mod sync_loop;
pub mod transfer;

#[cfg(test)]
mod testutil;

pub use client::GmailApi;
pub use delta::NewInboxMessage;
pub use sync_loop::{SyncHooks, SyncLoop, SyncLoopConfig};

pub type Result<T, E = anyhow::Error> = std::result::Result<T, E>;

/// What a module calls when it changed data the UI shows.
pub type Notify<'a> = &'a dyn Fn();

/// Hands out the Gmail client of an account.
pub type ClientFor = std::sync::Arc<dyn Fn(i64) -> std::sync::Arc<dyn GmailApi> + Send + Sync>;
