/**
 * Parser for docs/CHANGELOG.md-shaped markdown into structured entries
 * (version, date, grouped bullet items). Used to render the in-app "What's
 * new" changelog view from the same file that ships in the repo.
 */

export interface ChangelogGroup {
  title: string
  items: string[]
}

export interface ChangelogEntry {
  version: string
  date: string
  groups: ChangelogGroup[]
}

const VERSION_HEADING = /^##\s+(.+)$/
const GROUP_HEADING = /^###\s+(.+)$/
const BULLET = /^-\s+(.+)$/

/**
 * Parses docs/CHANGELOG.md-shaped markdown: `## <version> — <YYYY-MM-DD>`
 * headings, `### <Group>` bullet groups, `- ` bullets. Entries come back in
 * file order (the file is written newest-first). Content before the first
 * `## ` heading is skipped. A missing date yields date ''. Bullets that
 * appear before any `### ` group are collected into a group titled ''.
 * Any other line (stray text) is skipped — this never throws.
 */
export function parseChangelog(md: string): ChangelogEntry[] {
  const entries: ChangelogEntry[] = []
  let current: ChangelogEntry | null = null
  let currentGroup: ChangelogGroup | null = null

  for (const line of md.split(/\r?\n/)) {
    const versionMatch = line.match(VERSION_HEADING)
    if (versionMatch) {
      const rest = versionMatch[1]
      const emDashIndex = rest.indexOf('—')
      const version = (emDashIndex === -1 ? rest : rest.slice(0, emDashIndex)).trim()
      const date = emDashIndex === -1 ? '' : rest.slice(emDashIndex + 1).trim()
      current = { version, date, groups: [] }
      currentGroup = null
      entries.push(current)
      continue
    }

    if (!current) continue // before the first '## ' heading

    const groupMatch = line.match(GROUP_HEADING)
    if (groupMatch) {
      currentGroup = { title: groupMatch[1].trim(), items: [] }
      current.groups.push(currentGroup)
      continue
    }

    const bulletMatch = line.match(BULLET)
    if (bulletMatch) {
      if (!currentGroup) {
        currentGroup = { title: '', items: [] }
        current.groups.push(currentGroup)
      }
      currentGroup.items.push(bulletMatch[1].trim())
      continue
    }

    // malformed/stray line: skip
  }

  return entries
}
