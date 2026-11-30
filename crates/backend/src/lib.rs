//! `gn-backend`: the Gmail Native backend. [`Backend`] implements
//! `gn_core::MailBackend` (the UI/backend contract, successor of the Electron
//! `ipc.ts` handlers) on top of `gn-store`, `gn-google` and `gn-sync`, and owns
//! everything that runs without a UI call: the periodic sync loop, the outbox
//! sender honouring the undo-send window, the cross-account transfer worker,
//! native notifications, and the OS integration (autostart, default mail
//! client, single instance, `mailto:` hand-over).
//!
//! Typical `main.rs`:
//! ```ignore
//! let slot: Arc<OnceLock<Arc<Backend>>> = Arc::default();
//! let guard = gn_backend::acquire_single_instance({
//!     let slot = slot.clone();
//!     move |argv| if let Some(b) = slot.get() { b.on_second_instance(&argv); }
//! });
//! let Some(_guard) = guard else { return };   // another instance took over our argv
//! let backend = Backend::open(BackendOptions::new())?;
//! slot.set(backend.clone()).ok();
//! let first_seed = Backend::initial_mailto_seed(&std::env::args().collect::<Vec<_>>());
//! backend.start();
//! let events = backend.subscribe();           // feed the UI; `backend` is an `Arc<dyn MailBackend>`
//! ```

mod backend;
mod caches;
mod clients;
mod events;
mod loops;
pub mod notify;
mod options;
pub mod os;
mod remote_image;
#[cfg(test)]
mod testutil;
pub mod shell_mailto;
pub mod single_instance;

pub use backend::Backend;
pub use clients::{AuthDriver, GoogleAuth};
pub use notify::{Notifier, NotifierDeps, ToastContent, Toaster};
pub use options::{BackendOptions, DB_FILE, Overrides, default_data_dir};
pub use os::{APP_USER_MODEL_ID, OsIntegration};
pub use single_instance::{InstanceGuard, acquire_single_instance, acquire_single_instance_in};
