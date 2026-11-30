//! SQLite persistence for the global key/value `settings` table (JSON-encoded
//! values, camelCase keys exactly as the Electron build wrote them).
//! `get_settings`/`set_settings` read/write the app-wide `Settings` struct,
//! falling back per key to the default for missing, unknown or invalid
//! values; a separate per-account signature cache (`signature:<accountId>`
//! keys) lives in the same table for offline display and compose seeding.

use gn_core::settings::Settings;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value};

use crate::{Result, Store};

fn default_map() -> Map<String, Value> {
    match serde_json::to_value(Settings::default()) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

fn is_valid(map: &Map<String, Value>) -> bool {
    serde_json::from_value::<Settings>(Value::Object(map.clone())).is_ok()
}

/// Reads the settings object on an already-locked connection. Unknown keys in
/// the table are ignored; a key whose stored JSON is corrupt or no longer
/// matches its type keeps its default — the other keys are unaffected.
pub(crate) fn get_settings_on(conn: &Connection) -> Result<Settings> {
    let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let defaults = default_map();
    let mut parsed: Vec<(String, Value)> = Vec::new();
    for (key, raw) in rows {
        if !defaults.contains_key(&key) {
            continue; // tolerate unknown keys
        }
        // A corrupt value keeps the default.
        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
            parsed.push((key, v));
        }
    }

    // Fast path: everything stored is valid.
    let mut all = defaults.clone();
    all.extend(parsed.iter().cloned());
    if let Ok(s) = serde_json::from_value::<Settings>(Value::Object(all)) {
        return Ok(s);
    }

    // Some value has the wrong type: accept the keys one by one.
    let mut current = defaults;
    for (key, value) in parsed {
        let mut trial = current.clone();
        trial.insert(key.clone(), value);
        if is_valid(&trial) {
            current = trial;
        } else {
            log::warn!("ignoring invalid stored setting {key}");
        }
    }
    Ok(serde_json::from_value(Value::Object(current)).unwrap_or_default())
}

fn upsert_kv(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?, ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
}

fn signature_cache_key(account_id: i64) -> String {
    format!("signature:{account_id}")
}

// Crate-internal kv access for the per-account caches stored beside the typed keys.
pub(crate) fn get_kv_on(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn.query_row("SELECT value FROM settings WHERE key = ?", [key], |r| r.get(0)).optional()?)
}

pub(crate) fn set_kv_on(conn: &Connection, key: &str, value: &str) -> Result<()> {
    upsert_kv(conn, key, value)?;
    Ok(())
}

pub(crate) fn delete_kv_on(conn: &Connection, key: &str) -> Result<()> {
    conn.execute("DELETE FROM settings WHERE key = ?", [key])?;
    Ok(())
}

impl Store {
    /// The app settings; see [`get_settings_on`] for the per-key tolerance.
    pub fn get_settings(&self) -> Result<Settings> {
        get_settings_on(&self.conn.lock())
    }

    /// Writes every key of `settings`.
    pub fn set_settings(&self, settings: &Settings) -> Result<()> {
        let Value::Object(map) = serde_json::to_value(settings)? else {
            anyhow::bail!("settings did not serialise to an object");
        };
        self.write_settings_map(&map)
    }

    /// Partial upsert: writes only the given camelCase keys, leaving the rest
    /// untouched. Unknown keys and values of the wrong type are rejected before
    /// anything is written.
    pub fn set_settings_partial(&self, partial: &Map<String, Value>) -> Result<()> {
        let defaults = default_map();
        for (key, value) in partial {
            if !defaults.contains_key(key) {
                anyhow::bail!("unknown setting {key}");
            }
            let mut trial = defaults.clone();
            trial.insert(key.clone(), value.clone());
            if !is_valid(&trial) {
                anyhow::bail!("invalid value for setting {key}");
            }
        }
        self.write_settings_map(partial)
    }

    fn write_settings_map(&self, map: &Map<String, Value>) -> Result<()> {
        let conn = self.conn.lock();
        let tx = conn.unchecked_transaction()?;
        for (key, value) in map {
            upsert_kv(&tx, key, &serde_json::to_string(value)?)?;
        }
        Ok(tx.commit()?)
    }

    /// The cached per-account Gmail signature (for offline display and compose
    /// seeding), or `None` when nothing is cached yet.
    pub fn get_signature_cache(&self, account_id: i64) -> Result<Option<String>> {
        let raw = get_kv_on(&self.conn.lock(), &signature_cache_key(account_id))?;
        Ok(raw.and_then(|r| match serde_json::from_str::<Value>(&r) {
            Ok(Value::String(s)) => Some(s),
            _ => None,
        }))
    }

    pub fn set_signature_cache(&self, account_id: i64, value: &str) -> Result<()> {
        set_kv_on(&self.conn.lock(), &signature_cache_key(account_id), &serde_json::to_string(value)?)
    }
}

#[cfg(test)]
mod tests {
    use gn_core::settings::*;
    use gn_core::shortcuts::ShortcutOverrides;
    use gn_core::shortcuts::{KeyChord, ShortcutKeys, ShortcutOverride};
    use gn_core::theme::ThemeSetting;
    use serde_json::{Map, Value, json};

    use crate::testutil::store;

    fn partial(v: Value) -> Map<String, Value> {
        let Value::Object(m) = v else { panic!("object expected") };
        m
    }

    #[test]
    fn get_settings_returns_defaults_when_the_table_is_empty() {
        assert_eq!(store().get_settings().unwrap(), Settings::default());
    }

    #[test]
    fn set_get_round_trips_all_setting_kinds() {
        let s = store();
        let mut overrides = ShortcutOverrides::default();
        overrides.gmail.insert(
            gn_core::shortcuts::ShortcutAction::Archive,
            ShortcutOverride { keys: Some(ShortcutKeys::Single(KeyChord { key: "y".into(), shift: None, ctrl: None })) },
        );
        let settings = Settings {
            density: Density::Compact,
            pane_right: false,
            shortcuts: false,
            accent: AccentName::Purple,
            signature: "Cheers,\nLuca".into(),
            theme: ThemeSetting::Dark,
            dnd: true,
            quiet_hours: QuietHours { enabled: true, start: "21:00".into(), end: "07:30".into() },
            notify_marketing: true,
            sidebar_collapsed: true,
            auto_start: true,
            auto_load_images: false,
            notif_click: NotifClick::Focus,
            undo_send_seconds: UndoSendSeconds::S30,
            page_size: PageSize::P25,
            app_language: AppLanguage::Nl,
            shortcut_scheme: ShortcutScheme::Outlook,
            shortcut_overrides: overrides,
            ui_scale: UiScale::S125,
            pane_layout: PaneLayout::Bottom,
            list_width: PanelWidth::Wide,
            sidebar_width: PanelWidth::Narrow,
            reader_width: ReaderWidth::Comfortable,
            attachments_position: AttachmentsPosition::Bottom,
            hidden_system_views: vec!["spam".into(), "trash".into()],
            sidebar_density: Density::Compact,
            inbox_type: InboxType::Unread,
        };
        s.set_settings(&settings).unwrap();
        assert_eq!(s.get_settings().unwrap(), settings);
    }

    #[test]
    fn reads_the_json_the_electron_build_wrote() {
        let s = store();
        s.with_conn(|c| {
            for (k, v) in [
                ("density", r#""compact""#),
                ("quietHours", r#"{"enabled":true,"start":"21:00","end":"07:30"}"#),
                ("undoSendSeconds", "30"),
                ("uiScale", "125"),
                ("shortcutScheme", r#""outlook""#),
                ("shortcutOverrides", r#"{"gmail":{"archive":{"keys":{"key":"y"}},"snooze":{"keys":null}},"outlook":{"moveTo":{"keys":[{"key":"g"},{"key":"m"}]}}}"#),
                ("hiddenSystemViews", r#"["spam","trash"]"#),
            ] {
                c.execute("INSERT INTO settings (key, value) VALUES (?, ?)", [k, v]).unwrap();
            }
        });
        let got = s.get_settings().unwrap();
        assert_eq!(got.density, Density::Compact);
        assert_eq!(got.quiet_hours, QuietHours { enabled: true, start: "21:00".into(), end: "07:30".into() });
        assert_eq!(got.undo_send_seconds, UndoSendSeconds::S30);
        assert_eq!(got.ui_scale, UiScale::S125);
        assert_eq!(got.shortcut_scheme, ShortcutScheme::Outlook);
        assert_eq!(got.hidden_system_views, ["spam", "trash"]);
        assert_eq!(got.shortcut_overrides.gmail.len(), 2);
        assert_eq!(got.shortcut_overrides.outlook.len(), 1);
    }

    #[test]
    fn shortcut_scheme_defaults_to_gmail_and_round_trips_outlook() {
        let s = store();
        assert_eq!(s.get_settings().unwrap().shortcut_scheme, ShortcutScheme::Gmail);
        s.set_settings_partial(&partial(json!({ "shortcutScheme": "outlook" }))).unwrap();
        assert_eq!(s.get_settings().unwrap().shortcut_scheme, ShortcutScheme::Outlook);
    }

    #[test]
    fn a_key_never_written_to_the_store_reads_its_default() {
        let s = store();
        // A store populated before newer keys existed: write only the old ones.
        s.set_settings_partial(&partial(json!({
            "density": "compact", "paneRight": false, "shortcuts": false, "accent": "purple", "signature": "x"
        })))
        .unwrap();
        let got = s.get_settings().unwrap();
        let d = Settings::default();
        assert_eq!(got.theme, d.theme);
        assert_eq!(got.dnd, d.dnd);
        assert_eq!(got.quiet_hours, d.quiet_hours);
        assert_eq!(got.undo_send_seconds, d.undo_send_seconds);
        assert_eq!(got.page_size, d.page_size);
        assert_eq!(got.app_language, d.app_language);
        assert_eq!(got.shortcut_scheme, d.shortcut_scheme);
        assert_eq!(got.shortcut_overrides, d.shortcut_overrides);
        assert_eq!(got.density, Density::Compact);
    }

    #[test]
    fn set_settings_partial_is_a_partial_upsert() {
        let s = store();
        s.set_settings_partial(&partial(json!({ "accent": "red" }))).unwrap();
        s.set_settings_partial(&partial(json!({ "density": "compact" }))).unwrap();
        let got = s.get_settings().unwrap();
        assert_eq!(got.accent, AccentName::Red);
        assert_eq!(got.density, Density::Compact);
        assert_eq!(got.pane_right, Settings::default().pane_right); // still default
    }

    #[test]
    fn set_settings_partial_rejects_unknown_keys_and_wrong_types_without_writing() {
        let s = store();
        assert!(s.set_settings_partial(&partial(json!({ "accent": "red", "nope": 1 }))).is_err());
        assert!(s.set_settings_partial(&partial(json!({ "accent": "chartreuse" }))).is_err());
        assert_eq!(s.get_settings().unwrap(), Settings::default());
    }

    #[test]
    fn unknown_keys_in_the_table_are_tolerated() {
        let s = store();
        s.with_conn(|c| c.execute("INSERT INTO settings (key, value) VALUES ('legacyThing', '\"whatever\"')", []).unwrap());
        s.set_settings_partial(&partial(json!({ "accent": "green" }))).unwrap();
        assert_eq!(s.get_settings().unwrap(), Settings { accent: AccentName::Green, ..Settings::default() });
    }

    #[test]
    fn corrupt_or_mistyped_values_fall_back_per_key_not_for_the_whole_object() {
        let s = store();
        s.with_conn(|c| {
            for (k, v) in [
                ("accent", r#""green""#),         // valid
                ("density", "{not json"),          // corrupt JSON
                ("uiScale", "133"),                // not an allowed zoom value
                ("paneRight", r#""yes""#),         // wrong type
                ("quietHours", r#"{"enabled":1}"#), // wrong shape
                ("dnd", "true"),                   // valid
            ] {
                c.execute("INSERT INTO settings (key, value) VALUES (?, ?)", [k, v]).unwrap();
            }
        });
        let got = s.get_settings().unwrap();
        let d = Settings::default();
        assert_eq!(got.accent, AccentName::Green);
        assert!(got.dnd);
        assert_eq!(got.density, d.density);
        assert_eq!(got.ui_scale, d.ui_scale);
        assert_eq!(got.pane_right, d.pane_right);
        assert_eq!(got.quiet_hours, d.quiet_hours);
    }

    #[test]
    fn signature_cache_round_trips_per_account_and_is_none_when_unset() {
        let s = store();
        assert_eq!(s.get_signature_cache(7).unwrap(), None);
        s.set_signature_cache(7, "Cheers,\nLuca").unwrap();
        assert_eq!(s.get_signature_cache(7).unwrap().as_deref(), Some("Cheers,\nLuca"));
        assert_eq!(s.get_signature_cache(8).unwrap(), None); // per-account
        s.set_signature_cache(8, "Regards").unwrap();
        assert_eq!(s.get_signature_cache(7).unwrap().as_deref(), Some("Cheers,\nLuca"));
        s.set_signature_cache(7, "").unwrap(); // overwrite; empty is a real value
        assert_eq!(s.get_signature_cache(7).unwrap().as_deref(), Some(""));
    }

    #[test]
    fn signature_cache_does_not_leak_into_the_typed_settings() {
        let s = store();
        s.set_signature_cache(3, "Server sig").unwrap();
        assert_eq!(s.get_settings().unwrap(), Settings::default());
    }
}
