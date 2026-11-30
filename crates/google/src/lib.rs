//! Blocking Google clients for Gmail Native: OAuth + token handling (`auth`),
//! the Gmail REST layer (`gmail`), People directory search, avatar fetch, Drive
//! and Calendar free/busy. Everything is plain `ureq` + std threads; persistence
//! is abstracted behind small traits/closures so this crate never touches SQLite.
//! The single error type is [`GoogleError`], whose `kind` tells callers whether
//! to reconnect, show the scope banner, queue the action, or surface a failure.

pub mod auth;
pub mod avatar;
pub mod b64;
pub mod calendar;
pub mod drive;
pub mod error;
pub mod gmail;
mod http;
pub mod people;
#[cfg(test)]
mod testutil;

pub use error::{ErrorKind, GoogleError, GoogleResult, scope_outcome};
