//! Loads the OAuth client credentials (clientId/clientSecret) from the
//! `oauth.client.json` file shipped alongside the app, failing with a
//! descriptive error if the file is missing or malformed.

use std::path::Path;

use super::oauth::OAuthClientConfig;
use crate::error::{GoogleError, GoogleResult};

pub fn load_oauth_config(root_dir: &Path) -> GoogleResult<OAuthClientConfig> {
    let file = root_dir.join("oauth.client.json");
    let cfg: PartialConfig = std::fs::read_to_string(&file)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
        .map_err(|e| {
            GoogleError::other(format!(
                "Cannot read {} — create it with {{\"clientId\": \"...\", \"clientSecret\": \"...\"}} ({e})",
                file.display()
            ))
        })?;
    match (cfg.client_id, cfg.client_secret) {
        (Some(client_id), Some(client_secret)) if !client_id.is_empty() && !client_secret.is_empty() => {
            Ok(OAuthClientConfig { client_id, client_secret })
        }
        _ => Err(GoogleError::other(format!(
            "{} must contain non-empty \"clientId\" and \"clientSecret\"",
            file.display()
        ))),
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct PartialConfig {
    client_id: Option<String>,
    client_secret: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir_with(content: Option<&str>) -> std::path::PathBuf {
        let mut bytes = [0u8; 8];
        getrandom::fill(&mut bytes).unwrap();
        let dir = std::env::temp_dir().join(format!("gn-google-cfg-{}", crate::b64::encode_base64url(&bytes)));
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(c) = content {
            std::fs::write(dir.join("oauth.client.json"), c).unwrap();
        }
        dir
    }

    #[test]
    fn loads_valid_config() {
        let dir = dir_with(Some(r#"{"clientId":"id","clientSecret":"sec"}"#));
        let cfg = load_oauth_config(&dir).unwrap();
        assert_eq!(cfg, OAuthClientConfig { client_id: "id".into(), client_secret: "sec".into() });
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_file_names_the_path() {
        let dir = dir_with(None);
        let e = load_oauth_config(&dir).unwrap_err();
        assert!(e.message.contains("oauth.client.json"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn empty_or_missing_fields_are_rejected() {
        for body in [r#"{"clientId":"id"}"#, r#"{"clientId":"","clientSecret":"s"}"#, "not json"] {
            let dir = dir_with(Some(body));
            assert!(load_oauth_config(&dir).is_err(), "{body}");
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}
