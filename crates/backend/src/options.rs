//! Where the backend keeps its data and finds its OAuth client file, plus the
//! seams tests (and embedders) can override.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gn_google::auth::{TokenCipher, TokenRefresher};
use gn_sync::SyncLoopConfig;

use crate::clients::AuthDriver;
use crate::notify::Toaster;
use crate::os::OsIntegration;

/// The SQLite file inside the data dir (same name and schema as the Electron build).
pub const DB_FILE: &str = "gmail-native.db";

/// Electron's `userData` folder name, so an existing database opens unchanged.
const APP_DIR: &str = "gmail-native";

/// `%APPDATA%/gmail-native` on Windows (the platform data dir elsewhere).
pub fn default_data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join(APP_DIR)
}

/// Replaceable collaborators. Everything defaults to the real thing.
#[derive(Default)]
pub struct Overrides {
    /// Token encryption (default: DPAPI on Windows).
    pub cipher: Option<Arc<dyn TokenCipher>>,
    /// Consent flow + profile lookup used by add/reconnect (default: browser PKCE flow).
    pub auth: Option<Arc<dyn AuthDriver>>,
    /// Access-token minting (default: Google's token endpoint with the OAuth client file).
    pub refresher: Option<Arc<dyn TokenRefresher>>,
    /// Gmail API root, e.g. a local stub (default: Google).
    pub gmail_base_url: Option<String>,
    /// Native notification surface (default: Windows toasts).
    pub toaster: Option<Arc<dyn Toaster>>,
    /// Autostart / default-mail-app integration (default: the Windows registry).
    pub os: Option<Arc<dyn OsIntegration>>,
    /// Sync intervals (default: 45 s pass, 2 s between backfill pages).
    pub sync: Option<SyncLoopConfig>,
}

pub struct BackendOptions {
    /// Folder holding the database; created if missing.
    pub data_dir: PathBuf,
    /// Folders searched, in order, for `oauth.client.json`.
    pub oauth_dirs: Vec<PathBuf>,
    pub overrides: Overrides,
}

impl BackendOptions {
    /// The defaults: `%APPDATA%/gmail-native`, `oauth.client.json` next to the
    /// executable first, then the current directory (dev runs from the repo root).
    pub fn new() -> Self {
        Self::with_data_dir(default_data_dir())
    }

    pub fn with_data_dir(data_dir: impl Into<PathBuf>) -> Self {
        Self { data_dir: data_dir.into(), oauth_dirs: default_oauth_dirs(), overrides: Overrides::default() }
    }
}

impl Default for BackendOptions {
    fn default() -> Self {
        Self::new()
    }
}

fn default_oauth_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) {
        dirs.push(dir);
    }
    if let Ok(cwd) = std::env::current_dir()
        && !dirs.contains(&cwd)
    {
        dirs.push(cwd);
    }
    dirs
}

/// The first folder in `dirs` that holds an `oauth.client.json`.
pub(crate) fn find_oauth_dir(dirs: &[PathBuf]) -> Option<&Path> {
    dirs.iter().map(PathBuf::as_path).find(|d| d.join("oauth.client.json").is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_data_dir_is_the_electron_user_data_folder() {
        assert!(default_data_dir().ends_with("gmail-native"));
    }

    #[test]
    fn the_exe_dir_is_searched_before_the_working_directory() {
        let dirs = default_oauth_dirs();
        let exe_dir = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
        assert_eq!(dirs[0], exe_dir);
        assert!(dirs.contains(&std::env::current_dir().unwrap()));
    }

    #[test]
    fn find_oauth_dir_picks_the_first_folder_with_the_file() {
        let root = std::env::temp_dir().join(format!("gn-oauth-find-{}", std::process::id()));
        let (a, b, c) = (root.join("a"), root.join("b"), root.join("c"));
        for d in [&a, &b, &c] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(b.join("oauth.client.json"), "{}").unwrap();
        std::fs::write(c.join("oauth.client.json"), "{}").unwrap();
        assert_eq!(find_oauth_dir(&[a.clone(), b.clone(), c]), Some(b.as_path()));
        assert_eq!(find_oauth_dir(&[a]), None);
        let _ = std::fs::remove_dir_all(root);
    }
}
