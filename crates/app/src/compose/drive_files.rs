//! Pure helpers behind the Drive picker's card grid: bucketing files into the date sections the grid
//! renders (Today / Yesterday / Earlier this month / Earlier), recognising folders so they are drilled
//! into rather than inserted, sizing Drive's file-type icon, and the Markdown link inserted for a file.
//! Port of `compose/driveGroups.ts` and `compose/driveChip.ts`.
//!
//! The Electron composer inserted a bordered "chip" card; the Markdown body has no such element, so a
//! picked file becomes a plain `[name](link)`. The link is all a chip ever was: the app never attaches
//! or reshares the file, so recipients without access see Google's request-access page.

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone};
use gn_core::DriveFile;

use super::markdown::escape_link_text;
use super::urls::normalize_web_url;

pub const FOLDER_MIME: &str = "application/vnd.google-apps.folder";

pub fn is_folder(file: &DriveFile) -> bool {
    file.mime_type == FOLDER_MIME
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKey {
    Today,
    Yesterday,
    ThisMonth,
    Earlier,
}

impl GroupKey {
    /// The i18n key of the section heading.
    pub fn label_key(self) -> &'static str {
        match self {
            GroupKey::Today => "drive.groupToday",
            GroupKey::Yesterday => "drive.groupYesterday",
            GroupKey::ThisMonth => "drive.groupThisMonth",
            GroupKey::Earlier => "drive.groupEarlier",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DriveGroup {
    pub key: GroupKey,
    pub files: Vec<DriveFile>,
}

fn start_of_local_day(date: NaiveDate) -> i64 {
    let midnight = date.and_hms_opt(0, 0, 0).unwrap_or_default();
    Local.from_local_datetime(&midnight).earliest().map_or_else(|| midnight.and_utc().timestamp_millis(), |d| d.timestamp_millis())
}

/// Bucket by LOCAL calendar day, not by elapsed hours: a file touched at 23:50 yesterday is
/// "yesterday" at 00:10 today, even though that is 20 minutes ago.
fn bucket_for(modified_ms: i64, now_ms: i64) -> GroupKey {
    let Some(now) = Local.timestamp_millis_opt(now_ms).single() else { return GroupKey::Earlier };
    let today = start_of_local_day(now.date_naive());
    if modified_ms >= today {
        return GroupKey::Today;
    }
    let yesterday = now.date_naive().pred_opt().map_or(i64::MIN, start_of_local_day);
    if modified_ms >= yesterday {
        return GroupKey::Yesterday;
    }
    let month_start = NaiveDate::from_ymd_opt(now.year(), now.month(), 1).map_or(i64::MIN, start_of_local_day);
    if modified_ms >= month_start { GroupKey::ThisMonth } else { GroupKey::Earlier }
}

/// Groups come back in fixed chronological order and an empty bucket is omitted, so the grid never
/// renders a heading with nothing under it. Order within a group is the caller's (Drive already sorted
/// the response). An unparseable timestamp lands in `Earlier` instead of dropping the file.
pub fn group_by_modified(files: &[DriveFile], now_ms: i64) -> Vec<DriveGroup> {
    let order = [GroupKey::Today, GroupKey::Yesterday, GroupKey::ThisMonth, GroupKey::Earlier];
    let mut buckets: Vec<(GroupKey, Vec<DriveFile>)> = Vec::new();
    for file in files {
        let key = match DateTime::parse_from_rfc3339(&file.modified_time) {
            Ok(d) => bucket_for(d.timestamp_millis(), now_ms),
            Err(_) => GroupKey::Earlier,
        };
        match buckets.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => v.push(file.clone()),
            None => buckets.push((key, vec![file.clone()])),
        }
    }
    order
        .into_iter()
        .filter_map(|k| buckets.iter().position(|(bk, _)| *bk == k).map(|i| DriveGroup { key: k, files: buckets.swap_remove(i).1 }))
        .collect()
}

/// Drive hands back a 16px icon URL; the same path serves larger variants. `None` for anything that
/// is not a plain http(s) URL so a malformed `iconLink` can never reach an image source.
pub fn icon_url(icon_link: &str, size: u32) -> Option<String> {
    let lower = icon_link.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://")).then(|| icon_link.replace("/16/", &format!("/{size}/")))
}

/// The Markdown inserted for a picked file (`None` when its link is not a web address).
pub fn file_markdown(file: &DriveFile) -> Option<String> {
    let href = normalize_web_url(&file.web_view_link)?;
    Some(format!("[{}]({})", escape_link_text(&file.name), href.replace(' ', "%20").replace(')', "%29")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(id: &str, modified: &str) -> DriveFile {
        DriveFile {
            id: id.into(),
            name: format!("{id}.pdf"),
            mime_type: "application/pdf".into(),
            modified_time: modified.into(),
            web_view_link: format!("https://drive.google.com/file/d/{id}/view"),
            icon_link: "https://drive-thirdparty.googleusercontent.com/16/type/application/pdf".into(),
            drive_id: None,
            parents: None,
        }
    }

    fn local_iso(y: i32, m: u32, d: u32, h: u32) -> (String, i64) {
        let dt = Local.with_ymd_and_hms(y, m, d, h, 0, 0).single().expect("local time");
        (dt.to_rfc3339(), dt.timestamp_millis())
    }

    #[test]
    fn buckets_by_local_calendar_day() {
        let (_, now) = local_iso(2026, 7, 15, 12);
        let files = [
            file("today", &local_iso(2026, 7, 15, 1).0),
            file("yest", &local_iso(2026, 7, 14, 23).0),
            file("month", &local_iso(2026, 7, 2, 9).0),
            file("old", &local_iso(2026, 5, 2, 9).0),
            file("bad", "not a date"),
        ];
        let groups = group_by_modified(&files, now);
        let keys: Vec<GroupKey> = groups.iter().map(|g| g.key).collect();
        assert_eq!(keys, [GroupKey::Today, GroupKey::Yesterday, GroupKey::ThisMonth, GroupKey::Earlier]);
        assert_eq!(groups[3].files.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["old", "bad"]);
    }

    #[test]
    fn empty_buckets_are_omitted() {
        let (_, now) = local_iso(2026, 7, 15, 12);
        let groups = group_by_modified(&[file("a", &local_iso(2026, 7, 15, 8).0)], now);
        assert_eq!(groups.len(), 1);
        assert!(group_by_modified(&[], now).is_empty());
    }

    #[test]
    fn folders_icons_and_links() {
        let mut f = file("x", "");
        assert!(!is_folder(&f));
        f.mime_type = FOLDER_MIME.into();
        assert!(is_folder(&f));
        assert_eq!(icon_url(&f.icon_link, 64).as_deref(), Some("https://drive-thirdparty.googleusercontent.com/64/type/application/pdf"));
        assert!(icon_url("javascript:x", 64).is_none());
        let doc = file("a b", "");
        assert_eq!(file_markdown(&doc).as_deref(), Some("[a b.pdf](https://drive.google.com/file/d/a%20b/view)"));
        let mut bad = file("c", "");
        bad.web_view_link = "javascript:alert(1)".into();
        assert!(file_markdown(&bad).is_none());
    }
}
