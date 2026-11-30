//! Minimal Drive REST client for the compose "insert from Drive" picker: lists
//! recent files, searches by name, browses folders, and reaches the shared
//! drives the user belongs to, requesting only the fields the picker renders.
//! Every listing follows nextPageToken, bounded, and carries a request timeout.
//! Read-only: the app never downloads, uploads or reshares a file; inserting a
//! Drive file writes a link into the message body.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use gn_core::DriveFile;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::error::{GoogleError, GoogleResult};
use crate::gmail::client::TokenSource;
use crate::http::{Http, query};

const BASE: &str = "https://www.googleapis.com/drive/v3/files";
const FIELDS: &str = "nextPageToken,files(id,name,mimeType,modifiedTime,webViewLink,iconLink,driveId,parents)";
// Discovery reads one field off potentially thousands of rows, so it asks for
// nothing else: a driveId is ~30 bytes where a full row is ~400.
const DRIVE_ID_FIELDS: &str = "nextPageToken,files(driveId)";
// Drive caps a page at 1000 and returns a token for the rest. Without
// following it, a company Drive silently loses everything past the first
// page: which is how folders that plainly exist went missing from the
// picker. Bounded so a pathological account cannot spin here forever.
const MAX_PAGES: usize = 10;
// One page each. Recent is the landing view and wants to be scannable at a
// glance, so it stays short; search and "shared with me" are things you went
// looking for, where a longer list is worth the scroll.
const RECENT_PAGE_SIZE: u32 = 24;
const TOP_N_PAGE_SIZE: u32 = 60;
const DISCOVERY_PAGE_SIZE: u32 = 1000;
const DISCOVERY_MAX_PAGES: usize = 6;
// Discovery needs one row per drive, not every row. Once whole pages stop
// revealing a drive we have not already seen, the corpus is saturated and
// scanning further only costs latency.
const SATURATED_PAGES: u32 = 2;
// A picker that never resolves is worse than one that reports a failure.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// Shared-drive root listings run in parallel, this many at a time.
const PARALLEL_DRIVES: usize = 8;

// Drive v3 hides shared-drive ("Team Drive") content unless a request opts in.
// Without these two flags files.list only ever sees My Drive, which is why the
// picker used to show nothing from company drives even though Gmail's own web
// UI does. They widen the RESULTS, not the permissions: the user still only
// sees drives they are a member of, and the scope is still metadata-only.
const ALL_DRIVES: [(&str, &str); 2] = [("includeItemsFromAllDrives", "true"), ("supportsAllDrives", "true")];
const FOLDER_MIME: &str = "application/vnd.google-apps.folder";

/// One Drive row as the API sends it; every field may be missing.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawFile {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    mime_type: String,
    #[serde(default)]
    modified_time: String,
    #[serde(default)]
    web_view_link: String,
    #[serde(default)]
    icon_link: String,
    #[serde(default)]
    drive_id: Option<String>,
    #[serde(default)]
    parents: Option<Vec<String>>,
}

impl From<RawFile> for DriveFile {
    fn from(f: RawFile) -> Self {
        Self {
            id: f.id,
            name: f.name,
            mime_type: f.mime_type,
            modified_time: f.modified_time,
            web_view_link: f.web_view_link,
            icon_link: f.icon_link,
            drive_id: f.drive_id,
            parents: f.parents,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DriveIdOnly {
    #[serde(default)]
    drive_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page<T> {
    #[serde(default = "Vec::new")]
    files: Vec<T>,
    #[serde(default)]
    next_page_token: Option<String>,
}

// Drive query strings are single-quoted; a raw apostrophe would terminate the
// literal early. Backslashes are escaped first, so a backslash introduced to
// escape a quote is not itself re-escaped.
fn escape_query(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "\\'")
}

// Drive's own `orderBy: 'folder,name'`, applied client-side: the shared-drives
// listing is stitched together from several requests, so the server cannot sort
// it as a whole. Names compare case-insensitively (a stand-in for the TS
// `localeCompare`), lowercase first on a case-only tie.
fn by_folder_then_name(a: &DriveFile, b: &DriveFile) -> Ordering {
    let rank = |f: &DriveFile| usize::from(f.mime_type != FOLDER_MIME);
    rank(a)
        .cmp(&rank(b))
        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        .then_with(|| b.name.cmp(&a.name))
}

pub struct DriveClient {
    tokens: Arc<dyn TokenSource>,
    http: Http,
    base: String,
}

impl DriveClient {
    pub fn new(tokens: Arc<dyn TokenSource>) -> Self {
        Self { tokens, http: Http::new(REQUEST_TIMEOUT), base: BASE.to_owned() }
    }

    /// Point at a different files endpoint (tests).
    pub fn with_base_url(mut self, base: impl Into<String>) -> Self {
        self.base = base.into();
        self
    }

    /// Override the per-request timeout (tests).
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.http = Http::new(timeout);
        self
    }

    // Hands over one page at a time so a caller that only needs to scan
    // (discovery) can stop early (`on_page` returns false) instead of buying
    // every page it was allowed.
    fn pages<T: DeserializeOwned>(
        &self,
        params: &[(&str, String)],
        fields: &str,
        max_pages: usize,
        mut on_page: impl FnMut(Vec<T>) -> bool,
    ) -> GoogleResult<()> {
        let token = self.tokens.access_token(false)?;
        let mut page_token: Option<String> = None;
        for _ in 0..max_pages {
            let mut pairs: Vec<(&str, &str)> = vec![("fields", fields)];
            pairs.extend(ALL_DRIVES);
            pairs.extend(params.iter().map(|(k, v)| (*k, v.as_str())));
            if let Some(pt) = page_token.as_deref() {
                pairs.push(("pageToken", pt));
            }
            let res = self.http.get(&format!("{}?{}", self.base, query(pairs)), Some(&token))?;
            if !res.ok() {
                return Err(GoogleError::http(res.status, res.text()));
            }
            let page: Page<T> = serde_json::from_slice(&res.body)
                .map_err(|e| GoogleError::other(format!("Drive API: unexpected response: {e}")))?;
            if !on_page(page.files) {
                return Ok(());
            }
            match page.next_page_token.filter(|t| !t.is_empty()) {
                Some(t) => page_token = Some(t),
                None => return Ok(()),
            }
        }
        Ok(())
    }

    fn list(&self, params: &[(&str, String)], max_pages: usize) -> GoogleResult<Vec<DriveFile>> {
        let mut out = Vec::new();
        self.pages::<RawFile>(params, FIELDS, max_pages, |files| {
            out.extend(files.into_iter().map(DriveFile::from));
            true
        })?;
        Ok(out)
    }

    // Recent, search and "shared with me" are top-N views: the grid shows the
    // newest or best-matching handful and nobody scrolls to file 250. Completing
    // them cost ten sequential round-trips for results never rendered, so they
    // take a single, generous page. Browsing a folder is the opposite: there
    // the user is looking for one specific file, so those listings paginate.
    pub fn list_recent(&self, page_size: Option<u32>) -> GoogleResult<Vec<DriveFile>> {
        self.list(
            &[
                ("q", "trashed = false".to_owned()),
                ("orderBy", "modifiedTime desc".to_owned()),
                ("corpora", "allDrives".to_owned()),
                ("pageSize", page_size.unwrap_or(RECENT_PAGE_SIZE).to_string()),
            ],
            1,
        )
    }

    pub fn search(&self, query_text: &str, page_size: Option<u32>) -> GoogleResult<Vec<DriveFile>> {
        self.list(
            &[
                ("q", format!("name contains '{}' and trashed = false", escape_query(query_text))),
                ("corpora", "allDrives".to_owned()),
                ("pageSize", page_size.unwrap_or(TOP_N_PAGE_SIZE).to_string()),
            ],
            1,
        )
    }

    // One level of "My Drive". `root` is Drive's alias for the top-level folder,
    // so the same call serves both the root listing and drilling into a folder.
    // Folders sort first so navigation targets are not buried among files.
    pub fn list_folder(&self, parent_id: &str, page_size: Option<u32>) -> GoogleResult<Vec<DriveFile>> {
        self.list(
            &[
                ("q", format!("'{}' in parents and trashed = false", escape_query(parent_id))),
                ("orderBy", "folder,name".to_owned()),
                ("pageSize", page_size.unwrap_or(100).to_string()),
            ],
            MAX_PAGES,
        )
    }

    // Which shared drives exist, inferred from their contents.
    //
    // drives.list and drives.get both require the restricted drive/drive.readonly
    // scope (verified against Google's discovery document), so the drives cannot
    // be enumerated directly. Every file in a shared drive does carry its
    // driveId, though, so a scan over folders reveals the set.
    //
    // Folders rather than files: they are far rarer, so each page covers more
    // drives per row. Deliberately unsorted: orderBy would make the page ceiling
    // an alphabetical cut across every drive at once, hiding late-alphabet drives
    // entirely.
    fn shared_drive_ids(&self) -> GoogleResult<Vec<String>> {
        let mut ids: BTreeSet<String> = BTreeSet::new();
        let mut barren = 0;
        self.pages::<DriveIdOnly>(
            &[
                ("q", format!("mimeType = '{FOLDER_MIME}' and trashed = false")),
                ("corpora", "allDrives".to_owned()),
                ("pageSize", DISCOVERY_PAGE_SIZE.to_string()),
            ],
            DRIVE_ID_FIELDS,
            DISCOVERY_MAX_PAGES,
            |files| {
                let before = ids.len();
                ids.extend(files.into_iter().filter_map(|f| f.drive_id));
                barren = if ids.len() > before { 0 } else { barren + 1 };
                barren < SATURATED_PAGES
            },
        )?;
        Ok(ids.into_iter().collect())
    }

    // The root contents of every shared drive the user can reach, as one list.
    //
    // The drives are not shown as tiles because they cannot be named: files.get
    // on a shared drive's root returns the generic "Drive", so a drive-level view
    // would be N identical tiles. Their root entries do carry real names.
    //
    // Each drive's root is fetched in its own scoped request, in parallel. That
    // is what makes the listing complete: discovery only has to find a drive
    // once, from anywhere inside it, and the root listing then returns all of it.
    // A drive that cannot be read is skipped rather than failing the whole tab.
    pub fn list_shared_drive_folders(&self) -> GoogleResult<Vec<DriveFile>> {
        let ids = self.shared_drive_ids()?;
        let mut roots: Vec<DriveFile> = Vec::new();
        for batch in ids.chunks(PARALLEL_DRIVES) {
            std::thread::scope(|s| {
                let handles: Vec<_> = batch
                    .iter()
                    .map(|id| s.spawn(move || self.list_in_drive(id, None, None).unwrap_or_default()))
                    .collect();
                for h in handles {
                    roots.extend(h.join().unwrap_or_default());
                }
            });
        }
        roots.sort_by(by_folder_then_name);
        Ok(roots)
    }

    // One level inside a shared drive. Browsing a shared drive needs its id and
    // corpora=drive; passing the drive id as the parent lists its root.
    pub fn list_in_drive(
        &self,
        drive_id: &str,
        parent_id: Option<&str>,
        page_size: Option<u32>,
    ) -> GoogleResult<Vec<DriveFile>> {
        self.list(
            &[
                ("q", format!("'{}' in parents and trashed = false", escape_query(parent_id.unwrap_or(drive_id)))),
                ("orderBy", "folder,name".to_owned()),
                ("corpora", "drive".to_owned()),
                ("driveId", drive_id.to_owned()),
                ("pageSize", page_size.unwrap_or(100).to_string()),
            ],
            MAX_PAGES,
        )
    }

    pub fn list_shared_with_me(&self, page_size: Option<u32>) -> GoogleResult<Vec<DriveFile>> {
        self.list(
            &[
                ("q", "sharedWithMe = true and trashed = false".to_owned()),
                ("orderBy", "modifiedTime desc".to_owned()),
                ("pageSize", page_size.unwrap_or(TOP_N_PAGE_SIZE).to_string()),
            ],
            1,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

    use serde_json::{Value, json};

    use super::*;
    use crate::testutil::{Recorded, Reply, ScriptedTokens, StubServer};

    fn file() -> Value {
        json!({
            "id": "f1", "name": "Offerte.pdf", "mimeType": "application/pdf",
            "modifiedTime": "2026-07-20T10:00:00.000Z",
            "webViewLink": "https://drive.google.com/file/d/f1/view",
            "iconLink": "https://drive-thirdparty.googleusercontent.com/16/pdf"
        })
    }

    fn drive_file(over: Value) -> Value {
        let mut f = file();
        for (k, v) in over.as_object().unwrap() {
            f[k] = v.clone();
        }
        f
    }

    fn client(server: &StubServer) -> DriveClient {
        DriveClient::new(ScriptedTokens::new(&["tok"])).with_base_url(format!("{}/drive/v3/files", server.url))
    }

    fn one_file_server() -> StubServer {
        StubServer::script(vec![Reply::json(200, json!({"files": [file()]}))])
    }

    fn pages_server(pages: Vec<Value>) -> StubServer {
        StubServer::script(pages.into_iter().map(|p| Reply::json(200, p)).collect())
    }

    /// Serves a corpus-wide discovery scan (no driveId param) from `discovery`
    /// in order, and one scoped root listing per drive (driveId=X) from `roots`.
    fn drives_server(discovery: Vec<Value>, roots: Value) -> StubServer {
        let n = AtomicUsize::new(0);
        StubServer::start(move |req: &Recorded, _| {
            if let Some(drive_id) = req.param("driveId") {
                return match &roots[drive_id.as_str()] {
                    Value::Null => Reply::json(200, json!({"files": []})),
                    Value::Number(status) => Reply::text(status.as_u64().unwrap() as u16, "denied"),
                    files => Reply::json(200, json!({"files": files})),
                };
            }
            let i = n.fetch_add(1, AtomicOrdering::SeqCst);
            Reply::json(200, discovery[i.min(discovery.len() - 1)].clone())
        })
    }

    fn names(files: &[DriveFile]) -> Vec<&str> {
        files.iter().map(|f| f.name.as_str()).collect()
    }

    #[test]
    fn list_recent_orders_by_modified_time_descending() {
        let server = one_file_server();
        let files = client(&server).list_recent(Some(20)).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].id, "f1");
        assert_eq!(files[0].mime_type, "application/pdf");
        let req = &server.requests()[0];
        assert_eq!(req.param("orderBy").as_deref(), Some("modifiedTime desc"));
        assert_eq!(req.param("pageSize").as_deref(), Some("20"));
        assert_eq!(req.header("authorization"), Some("Bearer tok"));
    }

    #[test]
    fn list_recent_requests_exactly_the_fields_the_picker_renders() {
        let server = one_file_server();
        client(&server).list_recent(None).unwrap();
        let fields = server.requests()[0].param("fields").unwrap();
        for f in ["id", "name", "mimeType", "modifiedTime", "webViewLink", "iconLink"] {
            assert!(fields.contains(f), "{f}");
        }
    }

    #[test]
    fn search_builds_a_name_contains_query() {
        let server = one_file_server();
        client(&server).search("offerte", None).unwrap();
        assert_eq!(
            server.requests()[0].param("q").as_deref(),
            Some("name contains 'offerte' and trashed = false")
        );
    }

    #[test]
    fn search_escapes_quotes_and_backslashes() {
        let server = one_file_server();
        client(&server).search("o'brien", None).unwrap();
        assert_eq!(
            server.requests()[0].param("q").as_deref(),
            Some("name contains 'o\\'brien' and trashed = false")
        );
        client(&server).search("a\\'b", None).unwrap();
        assert_eq!(
            server.requests()[1].param("q").as_deref(),
            Some("name contains 'a\\\\\\'b' and trashed = false")
        );
    }

    #[test]
    fn trashed_files_are_excluded_from_a_plain_listing() {
        let server = one_file_server();
        client(&server).list_recent(None).unwrap();
        assert_eq!(server.requests()[0].param("q").as_deref(), Some("trashed = false"));
    }

    #[test]
    fn an_api_error_surfaces_its_status() {
        let server = StubServer::script(vec![Reply::text(403, "nope")]);
        let e = client(&server).list_recent(None).unwrap_err();
        assert_eq!(e.status, Some(403));
        assert!(!e.is_scope_insufficient());
    }

    #[test]
    fn an_insufficient_scope_error_is_classified() {
        let server = StubServer::script(vec![Reply::json(
            403,
            json!({"error": {"errors": [{"reason": "insufficientPermissions"}]}}),
        )]);
        assert!(client(&server).list_recent(None).unwrap_err().is_scope_insufficient());
    }

    // --- shared drives ---------------------------------------------------------
    // Drive v3 hides shared-drive content unless a request opts in; without these
    // flags the picker showed nothing from company drives even though Gmail's web
    // UI does.

    #[test]
    fn every_file_listing_opts_into_shared_drive_content() {
        let server = one_file_server();
        let c = client(&server);
        c.list_recent(None).unwrap();
        c.search("x", None).unwrap();
        c.list_folder("root", None).unwrap();
        c.list_shared_with_me(None).unwrap();
        let reqs = server.requests();
        assert_eq!(reqs.len(), 4);
        for r in reqs {
            assert_eq!(r.param("includeItemsFromAllDrives").as_deref(), Some("true"));
            assert_eq!(r.param("supportsAllDrives").as_deref(), Some("true"));
        }
    }

    #[test]
    fn recent_and_search_span_every_drive_the_user_can_reach() {
        let server = one_file_server();
        let c = client(&server);
        c.list_recent(None).unwrap();
        c.search("q", None).unwrap();
        for r in server.requests() {
            assert_eq!(r.param("corpora").as_deref(), Some("allDrives"));
        }
    }

    #[test]
    fn browsing_inside_a_shared_drive_scopes_the_query_to_that_drive() {
        let server = one_file_server();
        client(&server).list_in_drive("drv1", None, None).unwrap();
        let req = &server.requests()[0];
        assert_eq!(req.param("driveId").as_deref(), Some("drv1"));
        assert_eq!(req.param("corpora").as_deref(), Some("drive"));
        // No parent given: the drive id is its own root.
        assert_eq!(req.param("q").as_deref(), Some("'drv1' in parents and trashed = false"));
    }

    #[test]
    fn drilling_into_a_folder_inside_a_shared_drive_uses_the_folder_as_parent() {
        let server = one_file_server();
        client(&server).list_in_drive("drv1", Some("folder7"), None).unwrap();
        let req = &server.requests()[0];
        assert_eq!(req.param("q").as_deref(), Some("'folder7' in parents and trashed = false"));
        assert_eq!(req.param("driveId").as_deref(), Some("drv1"));
    }

    // --- shared-drive folders ---------------------------------------------------
    // drives.list AND drives.get both require the restricted drive/drive.readonly
    // scope, and files.get on a shared drive root returns the generic name
    // "Drive". So the picker shows the drives' top-level FOLDERS, which do carry
    // real names.

    #[test]
    fn never_calls_the_restricted_drives_endpoint() {
        let server = drives_server(vec![json!({"files": []})], json!({}));
        client(&server).list_shared_drive_folders().unwrap();
        assert!(server.requests().iter().all(|r| !r.target.contains("/drive/v3/drives")));
    }

    // The regression the user hit: a drive whose root folders never surfaced in the
    // corpus-wide scan contributed nothing at all. Discovery must need only ONE row
    // from anywhere inside a drive, however deeply nested, and the drive's root is
    // then listed completely, in its own scoped request.
    #[test]
    fn a_drive_discovered_from_a_deeply_nested_folder_still_lists_its_whole_root() {
        let server = drives_server(
            vec![json!({"files": [{"driveId": "dZ"}]})],
            json!({"dZ": [drive_file(json!({"id": "r1", "name": "Zaken", "mimeType": FOLDER_MIME, "driveId": "dZ", "parents": ["dZ"]}))]}),
        );
        let out = client(&server).list_shared_drive_folders().unwrap();
        assert_eq!(names(&out), vec!["Zaken"]);
        assert_eq!(out[0].drive_id.as_deref(), Some("dZ"));
        assert_eq!(out[0].parents.as_deref(), Some(&["dZ".to_owned()][..]));
    }

    #[test]
    fn every_discovered_drive_gets_its_own_scoped_root_listing() {
        let server = drives_server(
            vec![json!({"files": [{"driveId": "dA"}, {"driveId": "dB"}, {"driveId": "dA"}]})],
            json!({}),
        );
        client(&server).list_shared_drive_folders().unwrap();
        let reqs = server.requests();
        let mut scoped: Vec<String> = reqs.iter().filter_map(|r| r.param("driveId")).collect();
        scoped.sort();
        assert_eq!(scoped, vec!["dA", "dB"]);
        assert!(reqs.iter().filter(|r| r.param("driveId").is_some()).all(|r| r.param("corpora").as_deref() == Some("drive")));
    }

    #[test]
    fn one_unreadable_drive_does_not_sink_the_others() {
        let server = drives_server(
            vec![json!({"files": [{"driveId": "dA"}, {"driveId": "dB"}]})],
            json!({"dA": 403, "dB": [drive_file(json!({"id": "ok", "name": "Klanten", "mimeType": FOLDER_MIME}))]}),
        );
        let out = client(&server).list_shared_drive_folders().unwrap();
        assert_eq!(names(&out), vec!["Klanten"]);
    }

    #[test]
    fn results_are_folders_first_then_by_name() {
        let server = drives_server(
            vec![json!({"files": [{"driveId": "dA"}]})],
            json!({"dA": [
                drive_file(json!({"id": "1", "name": "Zebra", "mimeType": FOLDER_MIME})),
                drive_file(json!({"id": "2", "name": "Aanbod.pdf"})),
                drive_file(json!({"id": "3", "name": "Abonnementen", "mimeType": FOLDER_MIME})),
            ]}),
        );
        let out = client(&server).list_shared_drive_folders().unwrap();
        assert_eq!(names(&out), vec!["Abonnementen", "Zebra", "Aanbod.pdf"]);
    }

    // Discovery pays for bytes it never reads otherwise. It also must not sort:
    // orderBy turns the page ceiling into an alphabetical cut across every drive
    // at once, which is exactly how late-alphabet drives went missing.
    #[test]
    fn discovery_asks_for_one_field_and_does_not_sort() {
        let server = drives_server(vec![json!({"files": []})], json!({}));
        client(&server).list_shared_drive_folders().unwrap();
        let req = &server.requests()[0];
        assert_eq!(req.param("fields").as_deref(), Some("nextPageToken,files(driveId)"));
        assert_eq!(req.param("orderBy"), None);
        assert_eq!(req.param("corpora").as_deref(), Some("allDrives"));
        assert_eq!(req.param("pageSize").as_deref(), Some("1000"));
    }

    #[test]
    fn discovery_stops_once_pages_stop_revealing_new_drives() {
        let server = drives_server(
            vec![
                json!({"files": [{"driveId": "dA"}], "nextPageToken": "t1"}),
                json!({"files": [{"driveId": "dA"}], "nextPageToken": "t2"}),
                json!({"files": [{"driveId": "dA"}], "nextPageToken": "t3"}),
                json!({"files": [{"driveId": "dNEVER"}], "nextPageToken": "t4"}),
            ],
            json!({}),
        );
        client(&server).list_shared_drive_folders().unwrap();
        // Page 1 finds dA; pages 2 and 3 add nothing, so the scan gives up there.
        let discovery = server.requests().iter().filter(|r| r.param("driveId").is_none()).count();
        assert_eq!(discovery, 3);
    }

    #[test]
    fn an_account_with_no_shared_drives_yields_an_empty_list() {
        let server = drives_server(vec![json!({"files": [{}]})], json!({}));
        let out = client(&server).list_shared_drive_folders().unwrap();
        assert!(out.is_empty());
        assert!(server.requests().iter().all(|r| r.param("driveId").is_none()));
    }

    #[test]
    fn a_hung_request_times_out_instead_of_freezing_the_picker() {
        let server = StubServer::start(|_, _| {
            std::thread::sleep(Duration::from_millis(600));
            Reply::json(200, json!({"files": []}))
        });
        let e = client(&server).with_timeout(Duration::from_millis(150)).list_recent(None).unwrap_err();
        assert!(e.is_transient());
    }

    // --- pagination -------------------------------------------------------------
    // Without following nextPageToken every listing silently stopped at one page,
    // which is how folders that plainly exist went missing from the picker.

    #[test]
    fn browsing_a_folder_follows_next_page_token_and_concatenates_every_page() {
        let server = pages_server(vec![
            json!({"files": [drive_file(json!({"id": "a"}))], "nextPageToken": "t1"}),
            json!({"files": [drive_file(json!({"id": "b"}))], "nextPageToken": "t2"}),
            json!({"files": [drive_file(json!({"id": "c"}))]}),
        ]);
        let out = client(&server).list_folder("parent", None).unwrap();
        assert_eq!(out.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), vec!["a", "b", "c"]);
        let reqs = server.requests();
        assert_eq!(reqs.len(), 3);
        assert_eq!(reqs[0].param("pageToken"), None);
        assert_eq!(reqs[1].param("pageToken").as_deref(), Some("t1"));
        assert_eq!(reqs[2].param("pageToken").as_deref(), Some("t2"));
    }

    #[test]
    fn requests_next_page_token_in_fields_or_google_never_sends_one() {
        let server = pages_server(vec![json!({"files": []})]);
        client(&server).list_folder("p", None).unwrap();
        assert!(server.requests()[0].param("fields").unwrap().contains("nextPageToken"));
    }

    #[test]
    fn a_server_that_always_returns_a_token_cannot_spin_forever() {
        let server = pages_server(vec![json!({"files": [drive_file(json!({"id": "x"}))], "nextPageToken": "always"})]);
        let out = client(&server).list_folder("p", None).unwrap();
        assert_eq!(server.count(), 10);
        assert_eq!(out.len(), 10);
    }

    // A top-N view is not a listing to be completed: the grid shows the newest or
    // best-matching handful and the user never scrolls to file 250. Paginating one
    // cost ten sequential round-trips for results nobody looks at.
    #[test]
    fn top_n_views_take_one_page_even_when_more_are_offered() {
        type Call = fn(&DriveClient) -> GoogleResult<Vec<DriveFile>>;
        let calls: [(&str, Call); 3] = [
            ("list_recent", |c| c.list_recent(None)),
            ("search", |c| c.search("offerte", None)),
            ("list_shared_with_me", |c| c.list_shared_with_me(None)),
        ];
        for (name, call) in calls {
            let server = pages_server(vec![json!({"files": [drive_file(json!({"id": "x"}))], "nextPageToken": "more"})]);
            let out = call(&client(&server)).unwrap();
            assert_eq!(server.count(), 1, "{name}");
            assert_eq!(out.len(), 1, "{name}");
        }
    }

    // Recent is the landing view: a wall of results is worse than a short one you
    // can scan. Search and "shared with me" are deliberate lookups and may be long.
    #[test]
    fn recent_is_a_short_list_not_a_wall() {
        let server = pages_server(vec![json!({"files": []})]);
        client(&server).list_recent(None).unwrap();
        let size: u32 = server.requests()[0].param("pageSize").unwrap().parse().unwrap();
        assert!((12..=30).contains(&size));
    }

    #[test]
    fn search_returns_more_than_the_recent_landing_view() {
        let server = pages_server(vec![json!({"files": []})]);
        let c = client(&server);
        c.list_recent(None).unwrap();
        c.search("offerte", None).unwrap();
        let reqs = server.requests();
        let size = |i: usize| reqs[i].param("pageSize").unwrap().parse::<u32>().unwrap();
        assert!(size(1) > size(0));
    }

    #[test]
    fn folder_listing_queries_the_parent() {
        let server = one_file_server();
        client(&server).list_folder("it's", None).unwrap();
        let req = &server.requests()[0];
        assert_eq!(req.param("q").as_deref(), Some("'it\\'s' in parents and trashed = false"));
        assert_eq!(req.param("orderBy").as_deref(), Some("folder,name"));
        assert_eq!(req.param("pageSize").as_deref(), Some("100"));
    }
}
