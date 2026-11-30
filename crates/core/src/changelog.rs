//! Parser for `docs/CHANGELOG.md`-shaped markdown into structured entries
//! (version, date, grouped bullet items), used to render the in-app "What's
//! new" view from the same file that ships in the repo.

use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangelogGroup {
    pub title: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangelogEntry {
    pub version: String,
    pub date: String,
    pub groups: Vec<ChangelogGroup>,
}

static VERSION_HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^##\s+(.+)$").unwrap());
static GROUP_HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^###\s+(.+)$").unwrap());
static BULLET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^-\s+(.+)$").unwrap());

/// Parses `## <version> — <YYYY-MM-DD>` headings, `### <Group>` bullet groups
/// and `- ` bullets. Entries come back in file order (the file is written
/// newest-first). Content before the first `## ` heading is skipped. A missing
/// date yields `""`. Bullets before any `### ` group are collected into a
/// group titled `""`. Any other line (stray text) is skipped — this never fails.
pub fn parse_changelog(md: &str) -> Vec<ChangelogEntry> {
    let mut entries: Vec<ChangelogEntry> = Vec::new();

    for line in md.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(m) = VERSION_HEADING.captures(line) {
            let rest = &m[1];
            let (version, date) = match rest.split_once('—') {
                Some((v, d)) => (v.trim(), d.trim()),
                None => (rest.trim(), ""),
            };
            entries.push(ChangelogEntry { version: version.to_string(), date: date.to_string(), groups: Vec::new() });
            continue;
        }

        let Some(current) = entries.last_mut() else { continue }; // before the first '## ' heading

        if let Some(m) = GROUP_HEADING.captures(line) {
            current.groups.push(ChangelogGroup { title: m[1].trim().to_string(), items: Vec::new() });
            continue;
        }

        if let Some(m) = BULLET.captures(line) {
            if current.groups.is_empty() {
                current.groups.push(ChangelogGroup { title: String::new(), items: Vec::new() });
            }
            if let Some(group) = current.groups.last_mut() {
                group.items.push(m[1].trim().to_string());
            }
        }
        // malformed/stray line: skip
    }

    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(version: &str, date: &str, groups: &[(&str, &[&str])]) -> ChangelogEntry {
        ChangelogEntry {
            version: version.into(),
            date: date.into(),
            groups: groups
                .iter()
                .map(|(t, items)| ChangelogGroup { title: (*t).into(), items: items.iter().map(|s| s.to_string()).collect() })
                .collect(),
        }
    }

    #[test]
    fn empty_input() {
        assert!(parse_changelog("").is_empty());
    }

    #[test]
    fn skips_preamble() {
        let md = "# Changelog\n\nSome preamble text.\n\n## 1.0.0 — 2026-01-01\n\n### Added\n- Thing";
        assert_eq!(parse_changelog(md), vec![entry("1.0.0", "2026-01-01", &[("Added", &["Thing"])])]);
    }

    #[test]
    fn two_versions_in_file_order() {
        let md = "## 0.2.0 — 2026-07-13\n\n### Added\n- Gmail redesign\n- Archive view\n\n### Fixed\n- Draft autosave races\n\n## 0.1.0 — 2026-07-10\n\n### Added\n- Multi-account OAuth";
        assert_eq!(
            parse_changelog(md),
            vec![
                entry("0.2.0", "2026-07-13", &[("Added", &["Gmail redesign", "Archive view"]), ("Fixed", &["Draft autosave races"])]),
                entry("0.1.0", "2026-07-10", &[("Added", &["Multi-account OAuth"])]),
            ]
        );
    }

    #[test]
    fn missing_date_yields_empty_string() {
        assert_eq!(parse_changelog("## 0.9.0\n\n### Added\n- Something"), vec![entry("0.9.0", "", &[("Added", &["Something"])])]);
    }

    #[test]
    fn loose_bullets_go_into_an_untitled_group() {
        let md = "## 0.5.0 — 2026-02-02\n- Loose bullet before any group\n\n### Added\n- Grouped bullet";
        assert_eq!(
            parse_changelog(md),
            vec![entry("0.5.0", "2026-02-02", &[("", &["Loose bullet before any group"]), ("Added", &["Grouped bullet"])])]
        );
    }

    #[test]
    fn skips_stray_lines() {
        let md = "## 0.4.0 — 2026-03-03\nthis is a stray paragraph, not a bullet or heading\n### Added\n- Real bullet\nanother stray line";
        assert_eq!(parse_changelog(md), vec![entry("0.4.0", "2026-03-03", &[("Added", &["Real bullet"])])]);
    }

    #[test]
    fn handles_crlf() {
        let md = "## 1.0.0 — 2026-01-01\r\n### Added\r\n- Thing\r\n";
        assert_eq!(parse_changelog(md), vec![entry("1.0.0", "2026-01-01", &[("Added", &["Thing"])])]);
    }
}
