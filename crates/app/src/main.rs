//! Gmail Native entry point: single-instance guard, the real backend (SQLite + Gmail sync), then the UI.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::{Arc, OnceLock};

use gn_backend::{Backend, BackendOptions};

fn main() {
    env_logger::init();

    // GN_DATA_DIR points the database and single-instance port file at another folder, for
    // isolated test runs next to a real install.
    let options = match std::env::var_os("GN_DATA_DIR") {
        Some(dir) => BackendOptions::with_data_dir(dir),
        None => BackendOptions::new(),
    };

    // A later launch (e.g. a mailto: click) forwards its argv here and exits; the backend turns it
    // into FocusWindow / MailtoSeed events.
    let slot: Arc<OnceLock<Arc<Backend>>> = Arc::default();
    let guard = gn_backend::acquire_single_instance_in(&options.data_dir, {
        let slot = slot.clone();
        move |argv| {
            if let Some(backend) = slot.get() {
                backend.on_second_instance(&argv);
            }
        }
    });
    let Some(_guard) = guard else {
        log::info!("another instance is running; handed it our arguments");
        return;
    };

    let backend = match Backend::open(options) {
        Ok(b) => b,
        Err(e) => {
            log::error!("cannot open the backend: {e:#}");
            std::process::exit(1);
        }
    };
    if let Some(reason) = backend.oauth_config_error() {
        log::warn!("{reason}");
    }
    let _ = slot.set(backend.clone());
    let argv: Vec<String> = std::env::args().collect();
    let initial_seed = Backend::initial_mailto_seed(&argv);
    backend.start();

    gmail_native::run(backend.clone(), initial_seed);
    backend.shutdown();
}
