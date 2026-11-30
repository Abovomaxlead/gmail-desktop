//! Per-account service behind the Gmail-settings surface of the backend. Maps
//! between Gmail-native settings shapes and gn-core's app-facing types
//! (vacation, filters, send-as), runs each operation through a
//! `GmailSettingsClient`, and tracks whether the account's OAuth scope is
//! sufficient: a 403 insufficient-scope failure becomes
//! `SettingsOutcome::ScopeError` instead of an error. Persistence of the
//! signature / send-as caches is delegated to a `SettingsCache` the backend
//! supplies.

use std::collections::HashMap;
use std::sync::Arc;

use gn_core::scope::{SettingsOutcome, SettingsScopeState};
use gn_core::send_as::SendAsAlias;
use gn_core::{AutoForwardingStatus, FilterActions, FilterCriteria, FilterRow, FilterSpec, VacationSettings};
use parking_lot::Mutex;

use super::api_types::{
    GmailFilter, GmailFilterAction, GmailFilterCriteria, GmailImapSettings, GmailPopSettings, GmailSendAs,
    GmailVacationSettings,
};
use super::settings_client::GmailSettingsClient;
use crate::error::GoogleResult;

/// Where the service writes the offline caches (signature, send-as aliases).
/// Both default to no-ops so a caller without persistence can ignore them.
pub trait SettingsCache: Send + Sync {
    /// A fresh send-as list was fetched (not called on a scope error).
    fn store_send_as(&self, _account_id: i64, _aliases: &[SendAsAlias]) {}
    /// The primary signature was written to Gmail and confirmed.
    fn store_signature(&self, _account_id: i64, _html: &str) {}
}

struct NoCache;
impl SettingsCache for NoCache {}

// --- pure mappers between Gmail-native and app-facing shapes ---

fn from_gmail_vacation(v: &GmailVacationSettings) -> VacationSettings {
    VacationSettings {
        enabled: v.enable_auto_reply.unwrap_or(false),
        subject: v.response_subject.clone().unwrap_or_default(),
        body_plain_text: v.response_body_plain_text.clone().unwrap_or_default(),
        restrict_to_contacts: v.restrict_to_contacts.unwrap_or(false),
        start_time: v.start_time.as_deref().and_then(|t| t.trim().parse().ok()),
        end_time: v.end_time.as_deref().and_then(|t| t.trim().parse().ok()),
    }
}

fn to_gmail_vacation(v: &VacationSettings) -> GmailVacationSettings {
    GmailVacationSettings {
        enable_auto_reply: Some(v.enabled),
        response_subject: Some(v.subject.clone()),
        response_body_plain_text: Some(v.body_plain_text.clone()),
        restrict_to_contacts: Some(v.restrict_to_contacts),
        start_time: v.start_time.map(|t| t.to_string()),
        end_time: v.end_time.map(|t| t.to_string()),
        ..Default::default()
    }
}

fn from_gmail_filter(f: &GmailFilter) -> FilterRow {
    let c = f.criteria.clone().unwrap_or_default();
    FilterRow {
        id: f.id.clone().unwrap_or_default(),
        criteria: FilterCriteria {
            from: c.from,
            to: c.to,
            subject: c.subject,
            query: c.query,
            negated_query: c.negated_query,
            has_attachment: c.has_attachment,
        },
        actions: FilterActions {
            add_label_ids: f.action.as_ref().and_then(|a| a.add_label_ids.clone()).unwrap_or_default(),
            remove_label_ids: f.action.as_ref().and_then(|a| a.remove_label_ids.clone()).unwrap_or_default(),
        },
    }
}

fn to_gmail_criteria(c: &FilterCriteria) -> GmailFilterCriteria {
    GmailFilterCriteria {
        from: c.from.clone(),
        to: c.to.clone(),
        subject: c.subject.clone(),
        query: c.query.clone(),
        negated_query: c.negated_query.clone(),
        has_attachment: c.has_attachment,
        ..Default::default()
    }
}

// verificationStatus only applies to custom "from" addresses: the primary
// address carries none, and a Workspace-domain alias that needs no verification
// reports it as unspecified. So rather than allow-listing 'accepted' we reject
// the three states that genuinely block sending: a send from any of those would
// fail at the API.
const UNSENDABLE_VERIFICATION: [&str; 3] = ["pending", "expired", "rejected"];

fn from_gmail_send_as(s: &GmailSendAs) -> SendAsAlias {
    let is_primary = s.is_primary.unwrap_or(false);
    SendAsAlias {
        email: s.send_as_email.clone(),
        display_name: s.display_name.clone().unwrap_or_default(),
        is_primary,
        is_default: s.is_default.unwrap_or(false),
        verified: is_primary
            || !UNSENDABLE_VERIFICATION.contains(&s.verification_status.as_deref().unwrap_or("")),
        signature: s.signature.clone().unwrap_or_default(),
    }
}

type ClientFactory = dyn Fn(i64) -> GoogleResult<Arc<GmailSettingsClient>> + Send + Sync;

// The broker for every Gmail-settings call. Holds the per-account scope state,
// runs each operation server-first, and converts a 403-insufficient-scope
// failure into `SettingsOutcome::ScopeError` (marking the account) instead of
// returning an error. Every other error is still an error so the UI surfaces a
// real failure.
pub struct SettingsService {
    client_for: Box<ClientFactory>,
    scope_state: Mutex<HashMap<i64, SettingsScopeState>>,
    cache: Arc<dyn SettingsCache>,
}

impl SettingsService {
    pub fn new(client_for: impl Fn(i64) -> GoogleResult<Arc<GmailSettingsClient>> + Send + Sync + 'static) -> Self {
        Self { client_for: Box::new(client_for), scope_state: Mutex::default(), cache: Arc::new(NoCache) }
    }

    pub fn with_cache(mut self, cache: Arc<dyn SettingsCache>) -> Self {
        self.cache = cache;
        self
    }

    pub fn scope_state(&self, account_id: i64) -> SettingsScopeState {
        self.scope_state.lock().get(&account_id).copied().unwrap_or(SettingsScopeState::Unknown)
    }

    fn run<T>(
        &self,
        account_id: i64,
        op: impl FnOnce(&GmailSettingsClient) -> GoogleResult<SettingsOutcome<T>>,
    ) -> GoogleResult<SettingsOutcome<T>> {
        let result = (self.client_for)(account_id).and_then(|c| op(&c));
        match result {
            Ok(r) => {
                self.scope_state.lock().insert(account_id, SettingsScopeState::Ok);
                Ok(r)
            }
            Err(e) if e.is_scope_insufficient() => {
                self.scope_state.lock().insert(account_id, SettingsScopeState::Insufficient);
                Ok(SettingsOutcome::ScopeError)
            }
            Err(e) => Err(e),
        }
    }

    pub fn get_vacation(&self, account_id: i64) -> GoogleResult<SettingsOutcome<VacationSettings>> {
        self.run(account_id, |c| Ok(SettingsOutcome::Value(from_gmail_vacation(&c.get_vacation()?))))
    }

    pub fn set_vacation(&self, account_id: i64, v: &VacationSettings) -> GoogleResult<SettingsOutcome<VacationSettings>> {
        self.run(account_id, |c| {
            Ok(SettingsOutcome::Value(from_gmail_vacation(&c.update_vacation(&to_gmail_vacation(v))?)))
        })
    }

    // Signature lives on the PRIMARY sendAs alias only. With no primary there is
    // nothing to read and PATCHing a non-primary alias would silently edit the
    // wrong address, so we return `Unavailable` instead.
    pub fn get_signature(&self, account_id: i64) -> GoogleResult<SettingsOutcome<String>> {
        self.run(account_id, |c| {
            let aliases = c.list_send_as()?;
            Ok(match aliases.iter().find(|s| s.is_primary == Some(true)) {
                None => SettingsOutcome::Unavailable,
                Some(primary) => SettingsOutcome::Value(primary.signature.clone().unwrap_or_default()),
            })
        })
    }

    /// Server-first; the confirmed value is then handed to `SettingsCache::store_signature`
    /// (only a real server value: a scope error or no-primary result leaves the cache alone).
    pub fn set_signature(&self, account_id: i64, html: &str) -> GoogleResult<SettingsOutcome<String>> {
        let result = self.run(account_id, |c| {
            let aliases = c.list_send_as()?;
            let Some(primary) = aliases.iter().find(|s| s.is_primary == Some(true)) else {
                return Ok(SettingsOutcome::Unavailable);
            };
            let updated = c.update_primary_signature(&primary.send_as_email, html)?;
            Ok(SettingsOutcome::Value(updated.signature.unwrap_or_else(|| html.to_owned())))
        })?;
        if let SettingsOutcome::Value(sig) = &result {
            self.cache.store_signature(account_id, sig);
        }
        Ok(result)
    }

    // The account's send-as aliases, mapped to gn-core's SendAsAlias. Only the
    // list is exposed: every non-primary alias's signature is read-only for a
    // normal OAuth client (Google restricts patching those to domain-wide-
    // delegated service accounts), so the composer uses these signatures while
    // the General tab keeps editing the primary one through set_signature.
    /// A fresh list is handed to `SettingsCache::store_send_as` (a scope error leaves
    /// the existing cache alone rather than blanking the picker).
    pub fn list_send_as(&self, account_id: i64) -> GoogleResult<SettingsOutcome<Vec<SendAsAlias>>> {
        let result = self.run(account_id, |c| {
            Ok(SettingsOutcome::Value(c.list_send_as()?.iter().map(from_gmail_send_as).collect::<Vec<_>>()))
        })?;
        if let SettingsOutcome::Value(aliases) = &result {
            self.cache.store_send_as(account_id, aliases);
        }
        Ok(result)
    }

    pub fn list_filters(&self, account_id: i64) -> GoogleResult<SettingsOutcome<Vec<FilterRow>>> {
        self.run(account_id, |c| {
            Ok(SettingsOutcome::Value(c.list_filters()?.iter().map(from_gmail_filter).collect()))
        })
    }

    pub fn create_filter(&self, account_id: i64, spec: &FilterSpec) -> GoogleResult<SettingsOutcome<FilterRow>> {
        self.run(account_id, |c| {
            let created = c.create_filter(
                &to_gmail_criteria(&spec.criteria),
                &GmailFilterAction {
                    add_label_ids: Some(spec.actions.add_label_ids.clone()),
                    remove_label_ids: Some(spec.actions.remove_label_ids.clone()),
                    forward: None,
                },
            )?;
            Ok(SettingsOutcome::Value(from_gmail_filter(&created)))
        })
    }

    pub fn delete_filter(&self, account_id: i64, id: &str) -> GoogleResult<SettingsOutcome<()>> {
        self.run(account_id, |c| {
            c.delete_filter(id)?;
            Ok(SettingsOutcome::Value(()))
        })
    }

    pub fn get_imap(&self, account_id: i64) -> GoogleResult<SettingsOutcome<bool>> {
        self.run(account_id, |c| Ok(SettingsOutcome::Value(c.get_imap()?.enabled.unwrap_or(false))))
    }

    pub fn set_imap(&self, account_id: i64, enabled: bool) -> GoogleResult<SettingsOutcome<bool>> {
        self.run(account_id, |c| {
            let r = c.update_imap(&GmailImapSettings { enabled: Some(enabled), ..Default::default() })?;
            Ok(SettingsOutcome::Value(r.enabled.unwrap_or(enabled)))
        })
    }

    pub fn get_pop(&self, account_id: i64) -> GoogleResult<SettingsOutcome<bool>> {
        // POP is "on" unless its access window is disabled.
        self.run(account_id, |c| {
            Ok(SettingsOutcome::Value(c.get_pop()?.access_window.as_deref() != Some("disabled")))
        })
    }

    pub fn set_pop(&self, account_id: i64, enabled: bool) -> GoogleResult<SettingsOutcome<bool>> {
        self.run(account_id, |c| {
            let r = c.update_pop(&GmailPopSettings {
                // Enabling POP exposes mail from now on only: never the whole mailbox
                // ('allMail'), which would let a POP client re-download the full
                // archive on first connect.
                access_window: Some(if enabled { "fromNowOn" } else { "disabled" }.to_owned()),
                disposition: Some("leaveInInbox".to_owned()),
            })?;
            Ok(SettingsOutcome::Value(r.access_window.as_deref() != Some("disabled")))
        })
    }

    pub fn get_language(&self, account_id: i64) -> GoogleResult<SettingsOutcome<String>> {
        self.run(account_id, |c| {
            Ok(SettingsOutcome::Value(c.get_language()?.display_language.unwrap_or_default()))
        })
    }

    pub fn set_language(&self, account_id: i64, display_language: &str) -> GoogleResult<SettingsOutcome<String>> {
        self.run(account_id, |c| {
            let r = c.update_language(display_language)?;
            Ok(SettingsOutcome::Value(r.display_language.unwrap_or_else(|| display_language.to_owned())))
        })
    }

    pub fn get_auto_forwarding(&self, account_id: i64) -> GoogleResult<SettingsOutcome<AutoForwardingStatus>> {
        self.run(account_id, |c| {
            let r = c.get_auto_forwarding()?;
            Ok(SettingsOutcome::Value(AutoForwardingStatus {
                enabled: r.enabled.unwrap_or(false),
                email_address: r.email_address,
                disposition: r.disposition,
            }))
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::gmail::client::GmailClient;
    use crate::testutil::{Reply, ScriptedTokens, StubServer};

    const INSUFFICIENT: fn() -> Reply = || {
        Reply::json(403, json!({"error": {"code": 403, "errors": [{"reason": "insufficientPermissions"}]}}))
    };

    fn service(server: &StubServer) -> SettingsService {
        let base = format!("{}/gmail/v1/users/me", server.url);
        SettingsService::new(move |_| {
            Ok(Arc::new(GmailSettingsClient::from_client(
                GmailClient::new(ScriptedTokens::new(&["at"])).with_base_url(base.clone()).with_sleep(|_| {}),
            )))
        })
    }

    fn value<T: std::fmt::Debug>(o: GoogleResult<SettingsOutcome<T>>) -> T {
        match o.unwrap() {
            SettingsOutcome::Value(v) => v,
            other => panic!("expected a value, got {other:?}"),
        }
    }

    fn vacation() -> VacationSettings {
        VacationSettings {
            enabled: true,
            subject: "OOO".into(),
            body_plain_text: "Back Monday".into(),
            restrict_to_contacts: true,
            start_time: Some(1_700_000_000_000),
            end_time: Some(1_700_600_000_000),
        }
    }

    #[test]
    fn vacation_round_trips_through_the_app_shape() {
        let gmail = json!({
            "enableAutoReply": true, "responseSubject": "OOO", "responseBodyPlainText": "Back Monday",
            "restrictToContacts": true, "startTime": "1700000000000", "endTime": "1700600000000"
        });
        let server = StubServer::script(vec![Reply::json(200, gmail.clone()), Reply::json(200, gmail.clone())]);
        let svc = service(&server);

        let got = value(svc.get_vacation(1));
        assert_eq!(got, vacation());
        let set = value(svc.set_vacation(1, &vacation()));
        assert_eq!(set, got);

        let put = &server.requests()[1];
        assert_eq!(put.method, "PUT");
        // App number timestamps map back to Gmail string-epoch on the wire.
        assert_eq!(put.json(), gmail);
        assert_eq!(svc.scope_state(1), SettingsScopeState::Ok);
    }

    #[test]
    fn filter_create_posts_the_curated_spec_and_delete_calls_delete() {
        let created = json!({"id": "FILTER_1", "criteria": {"from": "noise@x.com"},
            "action": {"addLabelIds": ["TRASH"], "removeLabelIds": ["INBOX"]}});
        let server = StubServer::script(vec![Reply::json(200, created), Reply::status(200)]);
        let svc = service(&server);

        let spec = FilterSpec {
            criteria: FilterCriteria { from: Some("noise@x.com".into()), ..Default::default() },
            actions: FilterActions { add_label_ids: vec!["TRASH".into()], remove_label_ids: vec!["INBOX".into()] },
        };
        let row = value(svc.create_filter(1, &spec));
        assert_eq!(row, FilterRow { id: "FILTER_1".into(), criteria: spec.criteria.clone(), actions: spec.actions.clone() });
        let reqs = server.requests();
        assert_eq!(reqs[0].method, "POST");
        assert_eq!(
            reqs[0].json(),
            json!({"criteria": {"from": "noise@x.com"}, "action": {"addLabelIds": ["TRASH"], "removeLabelIds": ["INBOX"]}})
        );

        value(svc.delete_filter(1, "FILTER_1"));
        assert_eq!(server.requests()[1].method, "DELETE");
        assert!(server.requests()[1].target.contains("/settings/filters/FILTER_1"));
    }

    #[test]
    fn list_filters_tolerates_gmail_omitting_the_filter_key() {
        let server = StubServer::script(vec![Reply::json(200, json!({}))]);
        assert!(value(service(&server).list_filters(1)).is_empty());
    }

    #[test]
    fn imap_pop_language_round_trip() {
        let server = StubServer::script(vec![
            Reply::json(200, json!({"enabled": true})),
            Reply::json(200, json!({"accessWindow": "disabled"})),
            Reply::json(200, json!({"displayLanguage": "en"})),
        ]);
        let svc = service(&server);
        assert!(value(svc.get_imap(1)));
        assert!(!value(svc.get_pop(1)));
        assert_eq!(value(svc.get_language(1)), "en");
        assert!(server.requests().iter().all(|r| r.method == "GET"));
    }

    #[test]
    fn set_pop_enables_from_now_on_and_disables_with_the_disabled_window() {
        let server = StubServer::script(vec![
            Reply::json(200, json!({"accessWindow": "fromNowOn"})),
            Reply::json(200, json!({"accessWindow": "disabled"})),
        ]);
        let svc = service(&server);
        // Enabling never exposes the whole mailbox ('allMail'), only mail from now on.
        assert!(value(svc.set_pop(1, true)));
        assert_eq!(server.requests()[0].method, "PUT");
        assert_eq!(server.requests()[0].json(), json!({"accessWindow": "fromNowOn", "disposition": "leaveInInbox"}));
        assert!(!value(svc.set_pop(1, false)));
        assert_eq!(server.requests()[1].json(), json!({"accessWindow": "disabled", "disposition": "leaveInInbox"}));
    }

    #[test]
    fn set_imap_and_language_fall_back_to_the_requested_value() {
        let server = StubServer::script(vec![Reply::json(200, json!({})), Reply::json(200, json!({}))]);
        let svc = service(&server);
        assert!(value(svc.set_imap(1, true)));
        assert_eq!(server.requests()[0].json(), json!({"enabled": true}));
        assert_eq!(value(svc.set_language(1, "nl")), "nl");
        assert_eq!(server.requests()[1].json(), json!({"displayLanguage": "nl"}));
    }

    #[test]
    fn auto_forwarding_status_maps_optional_fields() {
        let server = StubServer::script(vec![Reply::json(
            200,
            json!({"enabled": true, "emailAddress": "f@x.com", "disposition": "archive"}),
        )]);
        assert_eq!(
            value(service(&server).get_auto_forwarding(1)),
            AutoForwardingStatus {
                enabled: true,
                email_address: Some("f@x.com".into()),
                disposition: Some("archive".into())
            }
        );
    }

    #[test]
    fn a_403_insufficient_scope_flips_scope_state_and_returns_scope_error() {
        let server = StubServer::script(vec![INSUFFICIENT()]);
        let svc = service(&server);
        assert_eq!(svc.scope_state(7), SettingsScopeState::Unknown);
        assert_eq!(svc.get_vacation(7).unwrap(), SettingsOutcome::ScopeError);
        assert_eq!(svc.scope_state(7), SettingsScopeState::Insufficient);
    }

    #[test]
    fn a_genuine_non_scope_error_is_still_an_error() {
        let server = StubServer::script(vec![Reply::json(500, json!({"error": "boom"}))]);
        let e = service(&server).get_vacation(1).unwrap_err();
        assert_eq!(e.status, Some(500));
    }

    #[test]
    fn a_plain_403_is_not_a_scope_gap() {
        let server = StubServer::script(vec![Reply::json(403, json!({"error": "forbidden"}))]);
        assert!(service(&server).get_vacation(1).is_err());
    }

    struct Recorder {
        send_as: Mutex<Vec<(i64, Vec<SendAsAlias>)>>,
        signatures: Mutex<Vec<(i64, String)>>,
    }

    impl SettingsCache for Recorder {
        fn store_send_as(&self, account_id: i64, aliases: &[SendAsAlias]) {
            self.send_as.lock().push((account_id, aliases.to_vec()));
        }
        fn store_signature(&self, account_id: i64, html: &str) {
            self.signatures.lock().push((account_id, html.to_owned()));
        }
    }

    #[test]
    fn signature_reads_and_writes_the_primary_alias_and_caches_the_write() {
        let list = json!({"sendAs": [
            {"sendAsEmail": "alias@x.com", "signature": "A", "isPrimary": false},
            {"sendAsEmail": "me@x.com", "signature": "old", "isPrimary": true}
        ]});
        let server = StubServer::script(vec![
            Reply::json(200, list.clone()),
            Reply::json(200, list),
            Reply::json(200, json!({"sendAsEmail": "me@x.com", "signature": "new", "isPrimary": true})),
        ]);
        let rec = Arc::new(Recorder { send_as: Mutex::default(), signatures: Mutex::default() });
        let svc = service(&server).with_cache(rec.clone());

        assert_eq!(value(svc.get_signature(1)), "old");
        assert!(rec.signatures.lock().is_empty(), "reading does not write the cache");
        assert_eq!(value(svc.set_signature(1, "new")), "new");
        let patch = &server.requests()[2];
        assert_eq!(patch.method, "PATCH");
        assert!(patch.target.contains("/settings/sendAs/me%40x.com"));
        assert_eq!(patch.json(), json!({"signature": "new"}));
        assert_eq!(*rec.signatures.lock(), vec![(1, "new".to_owned())]);
    }

    #[test]
    fn signature_is_unavailable_and_never_patches_a_non_primary_alias() {
        let list = json!({"sendAs": [{"sendAsEmail": "alias@x.com", "signature": "A", "isPrimary": false}]});
        let server = StubServer::script(vec![Reply::json(200, list.clone()), Reply::json(200, list)]);
        let rec = Arc::new(Recorder { send_as: Mutex::default(), signatures: Mutex::default() });
        let svc = service(&server).with_cache(rec.clone());
        assert_eq!(svc.get_signature(1).unwrap(), SettingsOutcome::Unavailable);
        assert_eq!(svc.set_signature(1, "new").unwrap(), SettingsOutcome::Unavailable);
        // Only the two list reads happened, no PATCH.
        assert!(server.requests().iter().all(|r| r.method == "GET"));
        assert!(rec.signatures.lock().is_empty());
    }

    fn send_as_service(sendas: serde_json::Value) -> (StubServer, SettingsService) {
        let server = StubServer::script(vec![Reply::json(200, json!({ "sendAs": sendas }))]);
        let svc = service(&server);
        (server, svc)
    }

    #[test]
    fn send_as_maps_the_gmail_shape() {
        let (_s, svc) = send_as_service(json!([
            {"sendAsEmail": "me@corp.com", "displayName": "Me", "isPrimary": true, "isDefault": true, "signature": "<p>hi</p>"}
        ]));
        assert_eq!(
            value(svc.list_send_as(1)),
            vec![SendAsAlias {
                email: "me@corp.com".into(),
                display_name: "Me".into(),
                is_primary: true,
                is_default: true,
                verified: true,
                signature: "<p>hi</p>".into()
            }]
        );
    }

    #[test]
    fn send_as_defaults_every_absent_field() {
        let (_s, svc) = send_as_service(json!([{"sendAsEmail": "bare@corp.com"}]));
        assert_eq!(
            value(svc.list_send_as(1)),
            vec![SendAsAlias {
                email: "bare@corp.com".into(),
                display_name: String::new(),
                is_primary: false,
                is_default: false,
                verified: true,
                signature: String::new()
            }]
        );
    }

    #[test]
    fn send_as_marks_pending_expired_and_rejected_unverified() {
        let (_s, svc) = send_as_service(json!([
            {"sendAsEmail": "a@corp.com", "verificationStatus": "pending"},
            {"sendAsEmail": "b@corp.com", "verificationStatus": "expired"},
            {"sendAsEmail": "c@corp.com", "verificationStatus": "rejected"},
            {"sendAsEmail": "d@corp.com", "verificationStatus": "accepted"},
        ]));
        let verified: Vec<bool> = value(svc.list_send_as(1)).iter().map(|a| a.verified).collect();
        assert_eq!(verified, vec![false, false, false, true]);
    }

    #[test]
    fn send_as_treats_unspecified_status_as_sendable() {
        // Workspace-domain aliases need no verification and report it unspecified.
        let (_s, svc) = send_as_service(json!([
            {"sendAsEmail": "team@corp.com", "verificationStatus": "verificationStatusUnspecified"}
        ]));
        assert!(value(svc.list_send_as(1))[0].verified);
    }

    #[test]
    fn send_as_keeps_the_primary_sendable_even_if_it_reports_pending() {
        let (_s, svc) = send_as_service(json!([
            {"sendAsEmail": "me@corp.com", "isPrimary": true, "verificationStatus": "pending"}
        ]));
        assert!(value(svc.list_send_as(1))[0].verified);
    }

    #[test]
    fn send_as_list_is_cached_but_a_scope_error_leaves_the_cache_alone() {
        let rec = Arc::new(Recorder { send_as: Mutex::default(), signatures: Mutex::default() });
        let server = StubServer::script(vec![
            Reply::json(200, json!({"sendAs": [{"sendAsEmail": "me@corp.com"}]})),
            INSUFFICIENT(),
        ]);
        let svc = service(&server).with_cache(rec.clone());
        assert!(matches!(svc.list_send_as(3).unwrap(), SettingsOutcome::Value(_)));
        assert_eq!(svc.list_send_as(3).unwrap(), SettingsOutcome::ScopeError);
        assert_eq!(svc.scope_state(3), SettingsScopeState::Insufficient);
        let cached = rec.send_as.lock();
        assert_eq!(cached.len(), 1);
        assert_eq!(cached[0].0, 3);
        assert_eq!(cached[0].1[0].email, "me@corp.com");
    }

    #[test]
    fn send_as_rethrows_a_non_scope_failure() {
        let server = StubServer::script(vec![Reply::json(500, json!({"error": "backend error"}))]);
        let e = service(&server).list_send_as(1).unwrap_err();
        assert!(e.message.contains("500"));
    }
}
