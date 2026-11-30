//! OS integration (Windows only; every function is a no-op elsewhere):
//!
//! * **Autostart** (`src/main/autostart.ts`): a value under
//!   `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` pointing at the current exe.
//! * **Default mail client**: Windows 10/11 will not let an app make itself the
//!   default (the `UserChoice` hash blocks it — which is why Electron's
//!   `setAsDefaultProtocolClient('mailto')` never took effect). What an app *can* do is
//!   register itself as a `mailto` URL handler (ProgId under `HKCU\Software\Classes`)
//!   plus the `RegisteredApplications` / `Capabilities` entries Windows needs to list it
//!   in Settings > Default apps; the user then picks it there. [`OsIntegration::set_default_mail_app`]
//!   registers, opens that Settings page, and reports whether Windows already lists
//!   us as the user's `mailto` choice.
//! * **Toast identity**: the AppUserModelID registration Windows requires before it
//!   shows an unpackaged app's toasts under our name.

use anyhow::Result;

/// The AppUserModelID toasts and the process are attributed to.
pub const APP_USER_MODEL_ID: &str = "GmailNative.Desktop";
/// ProgId of the `mailto:` URL handler.
pub const MAILTO_PROG_ID: &str = "GmailNative.Mailto";
/// Name under `RegisteredApplications` and `HKCU\Software`.
pub const REGISTERED_APP_NAME: &str = "GmailNative";
/// Name of the autostart value under the `Run` key.
pub const RUN_VALUE_NAME: &str = "GmailNative";

/// The OS-facing side effects of settings and onboarding. Replaceable in tests.
pub trait OsIntegration: Send + Sync {
    /// Applies the "open at login" setting.
    fn apply_auto_start(&self, enabled: bool) -> Result<()>;
    /// Whether Windows currently routes `mailto:` to us.
    fn is_default_mail_app(&self) -> Result<bool>;
    /// Registers the app as a `mailto:` handler and surfaces the Default apps page;
    /// returns whether it now is the default.
    fn set_default_mail_app(&self) -> Result<bool>;
}

/// The real integration: the Windows registry; no-ops on other platforms.
pub struct SystemOs;

impl OsIntegration for SystemOs {
    fn apply_auto_start(&self, enabled: bool) -> Result<()> {
        #[cfg(windows)]
        {
            registry::RegistryOs::system()?.set_auto_start(enabled)?;
        }
        #[cfg(not(windows))]
        let _ = enabled;
        Ok(())
    }

    fn is_default_mail_app(&self) -> Result<bool> {
        #[cfg(windows)]
        {
            Ok(registry::RegistryOs::system()?.is_default_mail_app())
        }
        #[cfg(not(windows))]
        {
            Ok(false)
        }
    }

    fn set_default_mail_app(&self) -> Result<bool> {
        #[cfg(windows)]
        {
            let os = registry::RegistryOs::system()?;
            os.register_mail_client()?;
            registry::open_default_apps_settings();
            Ok(os.is_default_mail_app())
        }
        #[cfg(not(windows))]
        {
            Ok(false)
        }
    }
}

/// Registers the AppUserModelID and attributes this process to it, so Windows
/// shows our toasts under the app name. Best effort.
pub fn register_app_user_model_id() -> Result<()> {
    #[cfg(windows)]
    {
        registry::RegistryOs::system()?.register_app_user_model_id()?;
        registry::set_process_app_user_model_id()?;
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) mod registry {
    use std::io;
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;

    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    use windows::core::HSTRING;
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    use super::{APP_USER_MODEL_ID, MAILTO_PROG_ID, REGISTERED_APP_NAME, RUN_VALUE_NAME};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    /// The registry paths we touch, relative to `HKEY_CURRENT_USER`. `software` is
    /// `Software`; tests point it at a throwaway subtree.
    pub struct RegistryOs {
        exe: PathBuf,
        software: String,
    }

    impl RegistryOs {
        pub fn system() -> io::Result<Self> {
            Ok(Self { exe: std::env::current_exe()?, software: "Software".to_owned() })
        }

        #[cfg(test)]
        pub fn sandboxed(exe: PathBuf, software: &str) -> Self {
            Self { exe, software: software.to_owned() }
        }

        fn hkcu() -> RegKey {
            RegKey::predef(HKEY_CURRENT_USER)
        }

        fn run_key(&self) -> String {
            format!(r"{}\Microsoft\Windows\CurrentVersion\Run", self.software)
        }

        fn quoted_exe(&self) -> String {
            format!("\"{}\"", self.exe.display())
        }

        pub fn set_auto_start(&self, enabled: bool) -> io::Result<()> {
            let (run, _) = Self::hkcu().create_subkey(self.run_key())?;
            if enabled {
                return run.set_value(RUN_VALUE_NAME, &self.quoted_exe());
            }
            match run.delete_value(RUN_VALUE_NAME) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                other => other,
            }
        }

        #[cfg(test)]
        pub fn auto_start_value(&self) -> Option<String> {
            Self::hkcu().open_subkey(self.run_key()).ok()?.get_value::<String, _>(RUN_VALUE_NAME).ok()
        }

        /// ProgId + capabilities + registered-application entries that make Windows list
        /// us under Settings > Default apps > Email / `mailto`.
        pub fn register_mail_client(&self) -> io::Result<()> {
            let hkcu = Self::hkcu();
            let exe = self.quoted_exe();

            let (prog, _) = hkcu.create_subkey(format!(r"{}\Classes\{MAILTO_PROG_ID}", self.software))?;
            prog.set_value("", &"URL:MailTo Protocol")?;
            prog.set_value("URL Protocol", &"")?;
            let (icon, _) = prog.create_subkey("DefaultIcon")?;
            icon.set_value("", &format!("{exe},0"))?;
            let (command, _) = prog.create_subkey(r"shell\open\command")?;
            command.set_value("", &format!("{exe} \"%1\""))?;

            let caps_path = format!(r"{}\{REGISTERED_APP_NAME}\Capabilities", self.software);
            let (caps, _) = hkcu.create_subkey(&caps_path)?;
            caps.set_value("ApplicationName", &"Gmail Native")?;
            caps.set_value("ApplicationDescription", &"A native Gmail client")?;
            let (urls, _) = caps.create_subkey("URLAssociations")?;
            urls.set_value("mailto", &MAILTO_PROG_ID)?;

            let (registered, _) = hkcu.create_subkey(format!(r"{}\RegisteredApplications", self.software))?;
            registered.set_value(REGISTERED_APP_NAME, &caps_path)
        }

        /// Whether the user's `mailto` choice (Windows' `UserChoice`) is our ProgId.
        pub fn is_default_mail_app(&self) -> bool {
            let path = format!(
                r"{}\Microsoft\Windows\Shell\Associations\UrlAssociations\mailto\UserChoice",
                self.software
            );
            Self::hkcu()
                .open_subkey(path)
                .and_then(|k| k.get_value::<String, _>("ProgId"))
                .is_ok_and(|id| id == MAILTO_PROG_ID)
        }

        pub fn register_app_user_model_id(&self) -> io::Result<()> {
            let (key, _) =
                Self::hkcu().create_subkey(format!(r"{}\Classes\AppUserModelId\{APP_USER_MODEL_ID}", self.software))?;
            key.set_value("DisplayName", &"Gmail Native")
        }

        #[cfg(test)]
        pub fn delete_sandbox(&self) {
            let _ = Self::hkcu().delete_subkey_all(&self.software);
        }

        #[cfg(test)]
        pub fn registered_command(&self) -> Option<String> {
            let path = format!(r"{}\Classes\{MAILTO_PROG_ID}\shell\open\command", self.software);
            Self::hkcu().open_subkey(path).ok()?.get_value::<String, _>("").ok()
        }

        #[cfg(test)]
        pub fn flag_user_choice(&self) {
            let path = format!(
                r"{}\Microsoft\Windows\Shell\Associations\UrlAssociations\mailto\UserChoice",
                self.software
            );
            let (key, _) = Self::hkcu().create_subkey(path).unwrap();
            key.set_value("ProgId", &MAILTO_PROG_ID).unwrap();
        }
    }

    pub fn set_process_app_user_model_id() -> windows::core::Result<()> {
        // SAFETY: plain FFI call with a valid, NUL-terminated wide string that lives for the call.
        unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP_USER_MODEL_ID)) }
    }

    /// Opens Settings > Default apps on our entry (`ms-settings:` URI via `cmd /c start`).
    pub fn open_default_apps_settings() {
        let uri = format!("ms-settings:defaultapps?registeredAppUser={REGISTERED_APP_NAME}");
        if let Err(e) = std::process::Command::new("cmd")
            .args(["/C", "start", "", &uri])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
        {
            log::warn!("[os] cannot open the Default apps page: {e}");
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// A throwaway registry subtree so the tests never touch real Run/Classes keys.
        struct Sandbox(RegistryOs);

        impl Sandbox {
            fn new(tag: &str) -> Self {
                let software = format!(r"Software\GmailNativeTest-{}-{tag}", std::process::id());
                Self(RegistryOs::sandboxed(PathBuf::from(r"C:\Apps\Gmail Native\gmail-native.exe"), &software))
            }
        }

        impl Drop for Sandbox {
            fn drop(&mut self) {
                self.0.delete_sandbox();
            }
        }

        #[test]
        fn auto_start_writes_and_removes_the_quoted_exe_run_value() {
            let sb = Sandbox::new("run");
            assert_eq!(sb.0.auto_start_value(), None);
            sb.0.set_auto_start(true).unwrap();
            assert_eq!(sb.0.auto_start_value().as_deref(), Some(r#""C:\Apps\Gmail Native\gmail-native.exe""#));
            sb.0.set_auto_start(false).unwrap();
            assert_eq!(sb.0.auto_start_value(), None);
            sb.0.set_auto_start(false).unwrap(); // removing an absent value is fine
        }

        #[test]
        fn registering_the_mail_client_writes_the_handler_and_capabilities() {
            let sb = Sandbox::new("mail");
            assert!(!sb.0.is_default_mail_app());
            sb.0.register_mail_client().unwrap();
            assert_eq!(
                sb.0.registered_command().as_deref(),
                Some(r#""C:\Apps\Gmail Native\gmail-native.exe" "%1""#)
            );
            // Registering alone never claims the default: Windows only lists us.
            assert!(!sb.0.is_default_mail_app());
            // Once the user picked us in Default apps, UserChoice names our ProgId.
            sb.0.flag_user_choice();
            assert!(sb.0.is_default_mail_app());
        }

        #[test]
        fn registering_twice_is_idempotent() {
            let sb = Sandbox::new("twice");
            sb.0.register_mail_client().unwrap();
            sb.0.register_mail_client().unwrap();
            assert!(sb.0.registered_command().is_some());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_identifiers_are_stable() {
        // The ProgId and AUMID are written to the user's registry: renaming them
        // would orphan existing registrations.
        assert_eq!(APP_USER_MODEL_ID, "GmailNative.Desktop");
        assert_eq!(MAILTO_PROG_ID, "GmailNative.Mailto");
    }
}
