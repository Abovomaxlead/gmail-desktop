//! Gmail REST layer: the HTTP client, raw API shapes, mapping into gn-core rows,
//! the outgoing MIME builder, and the `users.settings.*` client and service.

pub mod api_types;
pub mod client;
pub mod mapping;
pub mod mime;
pub mod settings_client;
pub mod settings_service;

pub use client::{GmailClient, TokenSource, fetch_profile_email};
pub use settings_client::GmailSettingsClient;
pub use settings_service::{SettingsCache, SettingsService};
