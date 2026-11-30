//! Integration test over the public API only: what `main.rs` does at startup.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use gn_backend::notify::NullToaster;
use gn_backend::{Backend, BackendOptions, DB_FILE, Overrides, OsIntegration};
use gn_core::settings::Settings;
use gn_core::types::{StoreChangedEvent, StoreScope};
use gn_core::{BackendEvent, MailBackend};

/// An OS integration that records autostart calls instead of touching the registry.
#[derive(Default)]
struct RecordingOs(AtomicUsize);

impl OsIntegration for RecordingOs {
    fn apply_auto_start(&self, _enabled: bool) -> anyhow::Result<()> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    fn is_default_mail_app(&self) -> anyhow::Result<bool> {
        Ok(false)
    }
    fn set_default_mail_app(&self) -> anyhow::Result<bool> {
        Ok(false)
    }
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("gn-backend-it-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn options(dir: &std::path::Path, os: Arc<RecordingOs>) -> BackendOptions {
    let mut opts = BackendOptions::with_data_dir(dir);
    opts.oauth_dirs = vec![]; // no oauth.client.json anywhere: the backend must still open
    opts.overrides = Overrides { os: Some(os), toaster: Some(Arc::new(NullToaster)), ..Overrides::default() };
    opts
}

#[test]
fn opens_in_a_temp_dir_lists_no_accounts_reads_and_sets_settings_and_streams_events() {
    let dir = temp_dir("open");
    let os = Arc::new(RecordingOs::default());
    let backend = Backend::open(options(&dir, os.clone())).expect("open");
    assert!(dir.join(DB_FILE).is_file(), "the database lives in the data dir");
    assert_eq!(backend.data_dir(), dir.as_path());

    // Subscribing before and after start must not panic, and each stream is independent.
    let events = backend.subscribe();
    backend.start();
    let late = backend.subscribe();

    assert!(backend.list_accounts().unwrap().is_empty());
    let defaults = backend.get_settings().unwrap();
    assert_eq!(defaults, Settings::default());

    let mut changed = defaults.clone();
    changed.sidebar_collapsed = !changed.sidebar_collapsed;
    let stored = backend.set_settings(changed.clone()).unwrap();
    assert_eq!(stored, changed);
    assert_eq!(backend.get_settings().unwrap(), changed);

    let expected = BackendEvent::StoreChanged(StoreChangedEvent { scope: StoreScope::Settings, account_id: None });
    assert_eq!(events.recv_timeout(Duration::from_secs(5)).unwrap(), expected);
    assert_eq!(late.recv_timeout(Duration::from_secs(5)).unwrap(), expected);
    assert_eq!(os.0.load(Ordering::SeqCst), 1, "start() reconciled autostart once; an unchanged flag is not re-applied");

    backend.sync_now().unwrap(); // nothing to sync, must not panic
    backend.shutdown();
    drop(backend);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reopening_the_same_data_dir_keeps_the_settings() {
    let dir = temp_dir("reopen");
    {
        let backend = Backend::open(options(&dir, Arc::default())).unwrap();
        let mut s = backend.get_settings().unwrap();
        s.dnd = true;
        backend.set_settings(s).unwrap();
        backend.shutdown();
    }
    let backend = Backend::open(options(&dir, Arc::default())).unwrap();
    assert!(backend.get_settings().unwrap().dnd);
    drop(backend);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_missing_oauth_file_is_reported_but_does_not_stop_the_app() {
    let dir = temp_dir("oauth");
    let backend = Backend::open(options(&dir, Arc::default())).unwrap();
    assert!(backend.oauth_config_error().unwrap().contains("oauth.client.json"));
    // Connecting an account then fails with that reason instead of hanging on a browser flow.
    let err = backend.add_account().unwrap_err().to_string();
    assert!(err.contains("oauth.client.json"), "{err}");
    drop(backend);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_oauth_file_is_found_in_a_search_dir() {
    let dir = temp_dir("oauth-found");
    let oauth_dir = dir.join("cfg");
    std::fs::create_dir_all(&oauth_dir).unwrap();
    std::fs::write(oauth_dir.join("oauth.client.json"), r#"{"clientId": "id", "clientSecret": "secret"}"#).unwrap();
    let mut opts = options(&dir, Arc::default());
    opts.oauth_dirs = vec![dir.join("missing"), oauth_dir];
    let backend = Backend::open(opts).unwrap();
    assert_eq!(backend.oauth_config_error(), None);
    drop(backend);
    let _ = std::fs::remove_dir_all(dir);
}
