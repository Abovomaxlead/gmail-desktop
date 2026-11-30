//! Google People API client for Workspace directory autocomplete: calls
//! people:searchDirectoryPeople with a bearer token and maps the raw response
//! into flat `DirectoryPerson` entries (one per email address) for the compose
//! recipient autocomplete feature.

use std::time::Duration;

use gn_core::DirectoryPerson;
use serde::Deserialize;

use crate::error::{GoogleError, GoogleResult};
use crate::http::{Http, query};

const SEARCH_URL: &str = "https://people.googleapis.com/v1/people:searchDirectoryPeople";
const TIMEOUT: Duration = Duration::from_secs(3);

// Google People API directory search (people:searchDirectoryPeople). The
// wire shape covers only what we read: every level may be missing.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SearchDirectoryResponse {
    #[serde(default)]
    pub people: Vec<Person>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Person {
    #[serde(default)]
    pub names: Vec<PersonName>,
    #[serde(default, rename = "emailAddresses")]
    pub email_addresses: Vec<PersonEmail>,
    #[serde(default)]
    pub photos: Vec<PersonPhoto>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PersonName {
    #[serde(default, rename = "displayName")]
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PersonEmail {
    #[serde(default)]
    pub value: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PersonPhoto {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub default: Option<bool>,
}

// Pure mapper: one DirectoryPerson per email address value. A person's
// first display name applies to all their addresses; nameless people are
// kept (None name), address-less people are dropped. A person's first photo
// applies to all their addresses too, EXCEPT when it's flagged `default`
// (Google's placeholder silhouette for people with no real photo) or has no
// url: both map to None rather than a link to a generic icon.
pub fn map_directory_response(json: &SearchDirectoryResponse) -> Vec<DirectoryPerson> {
    let mut out = Vec::new();
    for p in &json.people {
        let name = p.names.first().and_then(|n| n.display_name.clone());
        let photo_url = p
            .photos
            .first()
            .filter(|ph| ph.default != Some(true))
            .and_then(|ph| ph.url.clone())
            .filter(|u| !u.is_empty());
        for a in &p.email_addresses {
            if let Some(email) = a.value.as_deref().filter(|v| !v.is_empty()) {
                out.push(DirectoryPerson { name: name.clone(), email: email.to_owned(), photo_url: photo_url.clone() });
            }
        }
    }
    out
}

pub struct DirectoryClient {
    http: Http,
    url: String,
}

impl Default for DirectoryClient {
    fn default() -> Self {
        Self::new()
    }
}

impl DirectoryClient {
    pub fn new() -> Self {
        Self { http: Http::new(TIMEOUT), url: SEARCH_URL.to_owned() }
    }

    /// Point at a different endpoint (tests).
    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = url.into();
        self
    }

    // Thin wrapper with a hard 3s cap. Fails with a status-carrying error on
    // non-2xx and a transport error on timeout/network trouble: the caller
    // catches EVERYTHING and degrades to [] so composing never breaks.
    pub fn search_directory(&self, token: &str, query_text: &str) -> GoogleResult<Vec<DirectoryPerson>> {
        let qs = query([
            ("query", query_text),
            ("readMask", "names,emailAddresses,photos"),
            ("sources", "DIRECTORY_SOURCE_TYPE_DOMAIN_PROFILE"),
            ("pageSize", "10"),
        ]);
        let res = self.http.get(&format!("{}?{qs}", self.url), Some(token))?;
        if !res.ok() {
            return Err(GoogleError::http(res.status, format!("directory search failed: {}", res.status)));
        }
        let parsed: SearchDirectoryResponse = serde_json::from_slice(&res.body)
            .map_err(|e| GoogleError::other(format!("directory search: unexpected response: {e}")))?;
        Ok(map_directory_response(&parsed))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::testutil::{Reply, StubServer};

    fn map(v: Value) -> Vec<DirectoryPerson> {
        map_directory_response(&serde_json::from_value(v).unwrap())
    }

    fn person(name: Option<&str>, email: &str, photo: Option<&str>) -> DirectoryPerson {
        DirectoryPerson { name: name.map(Into::into), email: email.into(), photo_url: photo.map(Into::into) }
    }

    #[test]
    fn maps_first_display_name_and_email_address() {
        let out = map(json!({"people": [{
            "names": [{"displayName": "Ann Smith"}, {"displayName": "A. Smith"}],
            "emailAddresses": [{"value": "ann@corp.com"}]}]}));
        assert_eq!(out, vec![person(Some("Ann Smith"), "ann@corp.com", None)]);
    }

    #[test]
    fn multiple_addresses_yield_one_entry_each() {
        let out = map(json!({"people": [{
            "names": [{"displayName": "Bob Jones"}],
            "emailAddresses": [{"value": "bob@corp.com"}, {"value": "bob.jones@corp.com"}]}]}));
        assert_eq!(
            out,
            vec![person(Some("Bob Jones"), "bob@corp.com", None), person(Some("Bob Jones"), "bob.jones@corp.com", None)]
        );
    }

    #[test]
    fn missing_names_are_tolerated_as_none() {
        let out = map(json!({"people": [{"emailAddresses": [{"value": "noreply@corp.com"}]}]}));
        assert_eq!(out, vec![person(None, "noreply@corp.com", None)]);
    }

    #[test]
    fn people_without_addresses_and_valueless_entries_are_dropped() {
        assert!(map(json!({"people": [{"names": [{"displayName": "Ghost"}]}]})).is_empty());
        let out = map(json!({"people": [{"names": [{"displayName": "Cee"}],
            "emailAddresses": [{}, {"value": "cee@corp.com"}]}]}));
        assert_eq!(out, vec![person(Some("Cee"), "cee@corp.com", None)]);
    }

    #[test]
    fn empty_or_missing_people_map_to_empty() {
        assert!(map(json!({"people": []})).is_empty());
        assert!(map(json!({})).is_empty());
    }

    #[test]
    fn a_real_photo_applies_to_every_address_of_the_person() {
        let out = map(json!({"people": [{
            "names": [{"displayName": "Ann Smith"}],
            "emailAddresses": [{"value": "ann@corp.com"}, {"value": "ann.smith@corp.com"}],
            "photos": [{"url": "https://lh3.googleusercontent.com/a/ann", "default": false}]}]}));
        let url = Some("https://lh3.googleusercontent.com/a/ann");
        assert_eq!(
            out,
            vec![person(Some("Ann Smith"), "ann@corp.com", url), person(Some("Ann Smith"), "ann.smith@corp.com", url)]
        );
    }

    #[test]
    fn default_missing_empty_or_urlless_photos_map_to_none() {
        for photos in [
            json!([{"url": "https://lh3.googleusercontent.com/a/default-avatar", "default": true}]),
            json!(null),
            json!([]),
            json!([{"default": false}]),
        ] {
            let mut p = json!({"names": [{"displayName": "X"}], "emailAddresses": [{"value": "x@corp.com"}]});
            if !photos.is_null() {
                p["photos"] = photos;
            }
            assert_eq!(map(json!({"people": [p]})), vec![person(Some("X"), "x@corp.com", None)]);
        }
    }

    #[test]
    fn search_queries_the_people_api_with_the_bearer_token() {
        let server = StubServer::script(vec![Reply::json(
            200,
            json!({"people": [{"names": [{"displayName": "Ann Smith"}], "emailAddresses": [{"value": "ann@corp.com"}]}]}),
        )]);
        let client = DirectoryClient::new().with_url(format!("{}/v1/people:searchDirectoryPeople", server.url));
        let people = client.search_directory("tok-123", "ann").unwrap();
        let req = &server.requests()[0];
        assert_eq!(req.path(), "/v1/people:searchDirectoryPeople");
        assert_eq!(req.param("query").as_deref(), Some("ann"));
        assert_eq!(req.param("readMask").as_deref(), Some("names,emailAddresses,photos"));
        assert_eq!(req.param("sources").as_deref(), Some("DIRECTORY_SOURCE_TYPE_DOMAIN_PROFILE"));
        assert_eq!(req.param("pageSize").as_deref(), Some("10"));
        assert_eq!(req.header("authorization"), Some("Bearer tok-123"));
        assert_eq!(people, vec![person(Some("Ann Smith"), "ann@corp.com", None)]);
    }

    #[test]
    fn non_2xx_carries_the_status() {
        let server = StubServer::script(vec![Reply::json(403, json!({"error": {"status": "PERMISSION_DENIED"}}))]);
        let client = DirectoryClient::new().with_url(format!("{}/search", server.url));
        let e = client.search_directory("tok", "ann").unwrap_err();
        assert_eq!(e.status, Some(403));
    }
}
