//! Gmail REST client for the users.settings.* resources (vacation auto-reply,
//! send-as aliases/signature, filters, IMAP/POP, display language, auto-forwarding
//! status). Wraps `GmailClient` to reuse its shared HTTP/auth/retry machinery,
//! adding only the settings-specific endpoint methods.

use std::sync::Arc;

use serde_json::{Value, json};

use super::api_types::{
    GmailAutoForwarding, GmailFilter, GmailFilterAction, GmailFilterCriteria, GmailImapSettings,
    GmailLanguageSettings, GmailPopSettings, GmailSendAs, GmailVacationSettings,
};
use super::client::{GmailClient, TokenSource};
use crate::error::{GoogleError, GoogleResult};
use crate::http::encode_component;

// A thin wrapper over users.settings.* that reuses GmailClient's HTTP/token
// machinery (bearer auth, 401→refresh→retry, 429/5xx backoff, GoogleError). The
// base URL already ends in /users/me, so settings paths hang off /settings.
#[derive(Clone)]
pub struct GmailSettingsClient {
    inner: GmailClient,
}

fn to_json(v: &impl serde::Serialize) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

impl GmailSettingsClient {
    pub fn new(tokens: Arc<dyn TokenSource>) -> Self {
        Self { inner: GmailClient::new(tokens) }
    }

    /// Reuse an existing (possibly customised) Gmail client.
    pub fn from_client(inner: GmailClient) -> Self {
        Self { inner }
    }

    pub fn get_vacation(&self) -> GoogleResult<GmailVacationSettings> {
        self.inner.request("GET", "/settings/vacation", None)
    }

    pub fn update_vacation(&self, v: &GmailVacationSettings) -> GoogleResult<GmailVacationSettings> {
        self.inner.request("PUT", "/settings/vacation", Some(to_json(v)))
    }

    pub fn list_send_as(&self) -> GoogleResult<Vec<GmailSendAs>> {
        let r: Value = self.inner.request("GET", "/settings/sendAs", None)?;
        list_field(&r, "sendAs")
    }

    pub fn get_send_as(&self, send_as_email: &str) -> GoogleResult<GmailSendAs> {
        self.inner.request("GET", &format!("/settings/sendAs/{}", encode_component(send_as_email)), None)
    }

    // Signature editing on the PRIMARY alias works with gmail.settings.basic;
    // non-primary aliases need domain-wide authority (out of reach).
    pub fn update_primary_signature(&self, send_as_email: &str, signature: &str) -> GoogleResult<GmailSendAs> {
        self.inner.request(
            "PATCH",
            &format!("/settings/sendAs/{}", encode_component(send_as_email)),
            Some(json!({ "signature": signature })),
        )
    }

    pub fn list_filters(&self) -> GoogleResult<Vec<GmailFilter>> {
        let r: Value = self.inner.request("GET", "/settings/filters", None)?;
        list_field(&r, "filter")
    }

    pub fn create_filter(&self, criteria: &GmailFilterCriteria, action: &GmailFilterAction) -> GoogleResult<GmailFilter> {
        self.inner.request(
            "POST",
            "/settings/filters",
            Some(json!({ "criteria": to_json(criteria), "action": to_json(action) })),
        )
    }

    pub fn delete_filter(&self, id: &str) -> GoogleResult<()> {
        self.inner.request_unit("DELETE", &format!("/settings/filters/{}", encode_component(id)), None)
    }

    pub fn get_imap(&self) -> GoogleResult<GmailImapSettings> {
        self.inner.request("GET", "/settings/imap", None)
    }

    pub fn update_imap(&self, body: &GmailImapSettings) -> GoogleResult<GmailImapSettings> {
        self.inner.request("PUT", "/settings/imap", Some(to_json(body)))
    }

    pub fn get_pop(&self) -> GoogleResult<GmailPopSettings> {
        self.inner.request("GET", "/settings/pop", None)
    }

    pub fn update_pop(&self, body: &GmailPopSettings) -> GoogleResult<GmailPopSettings> {
        self.inner.request("PUT", "/settings/pop", Some(to_json(body)))
    }

    pub fn get_language(&self) -> GoogleResult<GmailLanguageSettings> {
        self.inner.request("GET", "/settings/language", None)
    }

    pub fn update_language(&self, display_language: &str) -> GoogleResult<GmailLanguageSettings> {
        self.inner.request("PUT", "/settings/language", Some(json!({ "displayLanguage": display_language })))
    }

    // READ only: updateAutoForwarding needs the restricted gmail.settings.sharing
    // scope, so the Forwarding tab displays status without an editor.
    pub fn get_auto_forwarding(&self) -> GoogleResult<GmailAutoForwarding> {
        self.inner.request("GET", "/settings/autoForwarding", None)
    }
}

/// `r[key]` as a list, `[]` when Gmail omits the key.
fn list_field<T: serde::de::DeserializeOwned>(r: &Value, key: &str) -> GoogleResult<Vec<T>> {
    match r.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(v) => serde_json::from_value(v.clone())
            .map_err(|e| GoogleError::other(format!("Gmail settings API: unexpected `{key}` shape: {e}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Reply, ScriptedTokens, StubServer};

    fn client(server: &StubServer) -> GmailSettingsClient {
        GmailSettingsClient::from_client(
            GmailClient::new(ScriptedTokens::new(&["at"]))
                .with_base_url(format!("{}/gmail/v1/users/me", server.url))
                .with_sleep(|_| {}),
        )
    }

    #[test]
    fn hits_the_settings_sub_paths_with_the_bearer_token() {
        let server = StubServer::script(vec![Reply::json(200, json!({"enableAutoReply": true}))]);
        let v = client(&server).get_vacation().unwrap();
        assert_eq!(v.enable_auto_reply, Some(true));
        let req = &server.requests()[0];
        assert_eq!(req.target, "/gmail/v1/users/me/settings/vacation");
        assert_eq!(req.header("authorization"), Some("Bearer at"));
    }

    #[test]
    fn path_segments_are_percent_encoded() {
        let server = StubServer::script(vec![Reply::json(200, json!({"sendAsEmail": "me@x.com"}))]);
        client(&server).update_primary_signature("me@x.com", "sig").unwrap();
        let req = &server.requests()[0];
        assert_eq!(req.method, "PATCH");
        assert_eq!(req.target, "/gmail/v1/users/me/settings/sendAs/me%40x.com");
        assert_eq!(req.json(), json!({"signature": "sig"}));
    }

    #[test]
    fn absent_collections_are_empty_lists() {
        let server = StubServer::script(vec![Reply::json(200, json!({}))]);
        let c = client(&server);
        assert!(c.list_filters().unwrap().is_empty());
        assert!(c.list_send_as().unwrap().is_empty());
    }

    #[test]
    fn filter_create_and_delete() {
        let server = StubServer::script(vec![Reply::json(200, json!({"id": "F1"})), Reply::status(200)]);
        let c = client(&server);
        let f = c
            .create_filter(
                &GmailFilterCriteria { from: Some("noise@x.com".into()), ..Default::default() },
                &GmailFilterAction { add_label_ids: Some(vec!["TRASH".into()]), ..Default::default() },
            )
            .unwrap();
        assert_eq!(f.id.as_deref(), Some("F1"));
        c.delete_filter("F1").unwrap();
        let reqs = server.requests();
        assert_eq!(
            reqs[0].json(),
            json!({"criteria": {"from": "noise@x.com"}, "action": {"addLabelIds": ["TRASH"]}})
        );
        assert_eq!((reqs[1].method.as_str(), reqs[1].path()), ("DELETE", "/gmail/v1/users/me/settings/filters/F1"));
    }
}
