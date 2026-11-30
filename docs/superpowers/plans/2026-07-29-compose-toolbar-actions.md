# Compose Toolbar Actions Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make every remaining non-functional control in the compose toolbar work — insert photo, Drive, layout, propose times, labels — and remove the one that cannot work (confidential mode).

**Architecture:** Pure, testable cores live in `src/shared/` and `src/main/`; React popovers under `src/renderer/src/components/compose/` are thin and own no composer state. `Composer.tsx` stays the single owner of `bodyRef` and `format()` — popovers hand back plain values and never touch the editable body. Two new read-only OAuth scopes (Drive, Calendar) are added last so the user reconnects once.

**Tech Stack:** Electron + React 19 + TypeScript, better-sqlite3, Vitest (node environment), Tailwind v4.

## Global Constraints

- **Spec:** `docs/superpowers/specs/2026-07-29-compose-toolbar-actions-design.md`. Read it before Task 1.
- **Branch:** `worktree-compose-redesign`. Worktree path: `/home/developer/projects/gmail-native/.claude/worktrees/compose-redesign`. All commands run from there.
- **No new runtime dependencies.** This project is deliberately dependency-light; templates, parsing, and URL building are hand-rolled.
- **i18n parity is TS-enforced.** `src/renderer/src/i18n/nl.ts` and `en.ts` are keyed `nl: Record<keyof typeof en, string>`. Every user-visible string goes through `t()` and lands in **both** files in the same commit, or typecheck fails. This includes `title`, `aria-label`, and placeholder text. See the `localizing-ui-strings` skill.
- **Every new file opens with a header comment** saying what it is and what it does. See the `documenting-files` skill.
- **No React component tests.** This repo has zero `.tsx` test files by convention. UI is verified by `npx tsc --noEmit`, `npm run build`, and the user's manual smoke. Put logic worth testing in pure `.ts` modules.
- **Run the FULL suite after every task** — `npx vitest run`, not a focused file. Migration and settings changes have silently broken `db.test.ts` and settings fixtures before.
- **Commit style:** type-only Conventional Commits, no scope (`feat:`, `fix:`, `refactor:`, `docs:`, `test:`). Body wrapped at ~72 chars. End with the trailer `Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>`, matching the rest of this branch.
- **Baseline:** 829 tests pass, 1 skipped, at `21c176a`. Task 1 shipped 9 tests (7 planned + 2 from its host:port fix), so counts from Task 1 onward run 2 higher than first written. Every task must leave the suite green.

## File Structure

**Create:**

| Path | Responsibility |
|---|---|
| `src/shared/urls.ts` | Scheme guard + normalisation for user-entered web addresses. Pure. |
| `src/shared/calendarUrl.ts` | Builds `calendar.google.com/render?action=TEMPLATE` URLs. Pure. |
| `src/main/store/compose_templates.ts` | CRUD over the `compose_templates` table. |
| `src/main/drive/client.ts` | Drive REST client — `files.list` recent + search. |
| `src/main/calendar/freebusy.ts` | Calendar `freebusy.query` client + the pure slot maths. |
| `src/renderer/src/components/compose/escape.ts` | `escapeHtml` / `escapeAttr`, moved out of `Composer.tsx`. |
| `src/renderer/src/components/compose/templates.ts` | Built-in layout HTML + `applyTemplate`. Pure. |
| `src/renderer/src/components/compose/driveChip.ts` | Builds the Drive link chip HTML. Pure. |
| `src/renderer/src/components/compose/LinkPopover.tsx` | Existing link popover, extracted. |
| `src/renderer/src/components/compose/ImagePopover.tsx` | Photo-by-URL popover. |
| `src/renderer/src/components/compose/DrivePicker.tsx` | Drive file list + search. |
| `src/renderer/src/components/compose/TimeSlotPicker.tsx` | Free-slot grid. |
| `src/renderer/src/components/compose/LayoutPicker.tsx` | Built-in + saved template tabs. |
| `src/renderer/src/components/compose/LabelMenu.tsx` | Label checkbox submenu. |

**Modify:** `src/renderer/src/components/Composer.tsx` (state owner), `src/renderer/src/App.tsx:1160` (signature marker), `src/main/store/db.ts` (migration 11), `src/main/sync/sender.ts` (apply labels), `src/main/auth/oauth.ts` (scopes), `src/main/ipc.ts`, `src/renderer/src/api.ts`, `src/shared/types.ts`, `src/renderer/src/components/icons.tsx`, both i18n files, `tests/db.test.ts`.

---

### Task 1: URL guard, insert photo, remove confidential mode

**Files:**
- Create: `src/shared/urls.ts`
- Test: `tests/urls.test.ts`
- Modify: `src/renderer/src/components/Composer.tsx` (`insertImage`, `applyLink`, toolbar), `src/renderer/src/components/icons.tsx`, `src/renderer/src/i18n/nl.ts`, `src/renderer/src/i18n/en.ts`

**Interfaces:**
- Consumes: nothing.
- Produces: `normalizeWebUrl(raw: string): string | null` — returns an `http:`/`https:` URL string, or `null` when the input is empty or carries any other scheme. Tasks 2 and 7 use it.

- [ ] **Step 1: Write the failing test**

`tests/urls.test.ts`:

```ts
// Tests: web-address normalisation and scheme guarding for user-entered URLs.

import { expect, test } from 'vitest'
import { normalizeWebUrl } from '../src/shared/urls'

test('prepends https to a bare host', () => {
  expect(normalizeWebUrl('example.com/a')).toBe('https://example.com/a')
})

test('keeps an existing http or https scheme', () => {
  expect(normalizeWebUrl('http://example.com')).toBe('http://example.com')
  expect(normalizeWebUrl('https://example.com')).toBe('https://example.com')
})

test('trims surrounding whitespace', () => {
  expect(normalizeWebUrl('  example.com  ')).toBe('https://example.com')
})

test('rejects empty input', () => {
  expect(normalizeWebUrl('')).toBeNull()
  expect(normalizeWebUrl('   ')).toBeNull()
})

test('rejects dangerous schemes regardless of case', () => {
  for (const raw of [
    'javascript:alert(1)',
    'JavaScript:alert(1)',
    '  JaVaScRiPt:alert(1)',
    'data:text/html,<script>',
    'data:image/png;base64,AAAA',
    'file:///etc/passwd',
    'vbscript:msgbox',
  ]) {
    expect(normalizeWebUrl(raw)).toBeNull()
  }
})

test('rejects schemes obfuscated with C0 control characters', () => {
  expect(normalizeWebUrl('java\tscript:alert(1)')).toBeNull()
  expect(normalizeWebUrl('java\nscript:alert(1)')).toBeNull()
  expect(normalizeWebUrl('\x01javascript:alert(1)')).toBeNull()
})

test('mailto is not a web address', () => {
  expect(normalizeWebUrl('mailto:a@b.com')).toBeNull()
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/urls.test.ts`
Expected: FAIL — cannot find module `../src/shared/urls`.

- [ ] **Step 3: Write the implementation**

`src/shared/urls.ts`:

```ts
/**
 * Normalises and guards user-entered web addresses (compose insert-link and
 * insert-photo). Strips C0 control characters that can hide a scheme, allows
 * only http/https, and prepends https to a bare host. Pure — no DOM.
 */

// C0 controls and DEL. Browsers ignore several of these inside a scheme, so
// "java\tscript:" navigates as javascript:. Strip before inspecting.
const CONTROL_CHARS = /[\x00-\x1F\x7F]/g

export function normalizeWebUrl(raw: string): string | null {
  const cleaned = raw.replace(CONTROL_CHARS, '').trim()
  if (!cleaned) return null
  const scheme = /^([a-z][a-z0-9+.-]*):/i.exec(cleaned)
  if (!scheme) return `https://${cleaned}`
  return /^https?$/i.test(scheme[1]) ? cleaned : null
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run tests/urls.test.ts`
Expected: PASS, 7 tests.

- [ ] **Step 5: Route the link popover through the guard**

In `Composer.tsx`, import `normalizeWebUrl` from `../../../shared/urls` and replace the scheme logic in `applyLink`. `mailto:` must keep working for links, so handle it before calling the guard:

```ts
const applyLink = (): void => {
  const raw = linkUrl.trim()
  if (!raw) return
  const href = /^mailto:/i.test(raw) ? raw : normalizeWebUrl(raw)
  if (!href) {
    setLinkError(true)
    return
  }
  const text = linkText.trim() || raw
  bodyRef.current?.focus()
  const sel = window.getSelection()
  if (sel && linkRange.current) {
    sel.removeAllRanges()
    sel.addRange(linkRange.current)
  }
  format(
    'insertHTML',
    `<a href="${escapeAttr(href)}" target="_blank" rel="noopener noreferrer">${escapeHtml(text)}</a>`,
  )
  setLinkOpen(false)
  setLinkError(false)
  linkRange.current = null
  scheduleAutosave()
}
```

Add `const [linkError, setLinkError] = useState(false)` beside the other link state, reset it to `false` in `openLinkDialog`, and render `{linkError && <p className="px-3 pb-2 text-xs text-[var(--danger)]">{t('composer.invalidUrl')}</p>}` inside the existing link popover above its button row.

- [ ] **Step 6: Replace the broken photo prompt**

Add state beside the link state:

```ts
const [imageOpen, setImageOpen] = useState(false)
const [imageUrl, setImageUrl] = useState('')
const [imageError, setImageError] = useState(false)
const imageRange = useRef<Range | null>(null)
```

Replace `insertImage` (currently `Composer.tsx:243`) with an open/apply pair mirroring the link popover:

```ts
const openImageDialog = (): void => {
  const sel = window.getSelection()
  imageRange.current =
    sel && sel.rangeCount > 0 && bodyRef.current?.contains(sel.anchorNode)
      ? sel.getRangeAt(0).cloneRange()
      : null
  setImageUrl('')
  setImageError(false)
  setImageOpen(true)
}

const applyImage = (): void => {
  const src = normalizeWebUrl(imageUrl)
  if (!src) {
    setImageError(true)
    return
  }
  bodyRef.current?.focus()
  const sel = window.getSelection()
  if (sel && imageRange.current) {
    sel.removeAllRanges()
    sel.addRange(imageRange.current)
  }
  format('insertHTML', `<img src="${escapeAttr(src)}" alt="">`)
  setImageOpen(false)
  imageRange.current = null
  scheduleAutosave()
}
```

Wrap the photo button in `<div className="relative flex flex-none">`, point its `onClick` at `openImageDialog`, and render a popover below it copying the link popover's markup: one labelled input bound to `imageUrl`, `onKeyDown` mapping Enter → `applyImage()` and Escape → `setImageOpen(false)`, the `imageError` line, a full-screen `fixed inset-0 z-40` click-catcher, and Cancel / Apply buttons. Give the input `onMouseDown={(e) => e.stopPropagation()}` so clicking it does not dismiss the popover.

- [ ] **Step 7: Remove confidential mode**

- Delete the confidential-mode `<button>` block (currently `Composer.tsx:753-761`).
- Remove `Confidential` from the icon import list in `Composer.tsx`.
- Remove the `Confidential` export from `icons.tsx` — confirm with `grep -rn "Confidential" src/` that nothing else uses it.
- Delete `'composer.confidentialMode'` from `nl.ts` and `en.ts`.

- [ ] **Step 8: Add the new i18n keys**

Add to both locale files, in the `composer.` block:

`nl.ts`:
```ts
  'composer.imageUrlPlaceholder': 'https://voorbeeld.nl/foto.jpg',
  'composer.applyImage': 'Invoegen',
  'composer.invalidUrl': 'Voer een geldig http- of https-adres in',
```

`en.ts`:
```ts
  'composer.imageUrlPlaceholder': 'https://example.com/photo.jpg',
  'composer.applyImage': 'Insert',
  'composer.invalidUrl': 'Enter a valid http or https address',
```

`composer.imageUrl` ("Afbeeldings-URL" / image URL) already exists and becomes the field label.

- [ ] **Step 9: Verify the whole suite and the build**

Run: `npx vitest run && npx tsc --noEmit && npm run build`
Expected: 836 tests pass / 1 skipped, no type errors, build succeeds.

- [ ] **Step 10: Commit**

```bash
git add src/shared/urls.ts tests/urls.test.ts src/renderer/src/components/Composer.tsx \
        src/renderer/src/components/icons.tsx src/renderer/src/i18n/nl.ts src/renderer/src/i18n/en.ts
git commit -m "$(cat <<'EOF'
feat: fix insert photo and drop confidential mode

window.prompt() is unsupported in Electron, so the photo button never
inserted anything. Replace it with the same in-app popover the link
button uses, and route both through a shared web-address guard that
allows only http/https — rejecting javascript:, data: and schemes
obfuscated with control characters.

Remove the confidential-mode button: the Gmail API cannot create
confidential messages, so the control could never work.

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 2: Extract popovers into `components/compose/`

Pure refactor. No behaviour change, no new strings. The suite must stay green with **zero test edits** — if a test needs changing, the refactor changed behaviour and is wrong.

**Files:**
- Create: `src/renderer/src/components/compose/escape.ts`, `LinkPopover.tsx`, `ImagePopover.tsx`
- Modify: `src/renderer/src/components/Composer.tsx`

**Interfaces:**
- Consumes: `normalizeWebUrl` (Task 1).
- Produces:
  - `escapeHtml(s: string): string`, `escapeAttr(s: string): string`
  - `<LinkPopover open text url error onText onUrl onApply onClose />`
  - `<ImagePopover open url error onUrl onApply onClose />`

  Both take `open: boolean`, controlled values, `onApply: () => void`, `onClose: () => void`, and render `null` when closed. Tasks 4–9 follow this exact prop shape for their pickers.

- [ ] **Step 1: Move the escape helpers**

Create `src/renderer/src/components/compose/escape.ts`:

```ts
/**
 * HTML escaping for values the composer injects into the contentEditable body
 * via insertHTML. escapeAttr additionally escapes double quotes so a value is
 * safe inside a double-quoted attribute. Pure.
 */

export function escapeHtml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
}

export function escapeAttr(s: string): string {
  return escapeHtml(s).replace(/"/g, '&quot;')
}
```

Delete both functions from `Composer.tsx` (currently lines 71-76) and import them from `./compose/escape`.

- [ ] **Step 2: Run the suite to confirm nothing broke**

Run: `npx vitest run && npx tsc --noEmit`
Expected: 838 pass / 1 skipped, no type errors.

- [ ] **Step 3: Extract `LinkPopover`**

Create `src/renderer/src/components/compose/LinkPopover.tsx` with this contract, moving the existing JSX verbatim:

```tsx
/**
 * Compose insert-link popover: display-text and web-address fields with
 * Enter/Escape handling. Controlled — owns no composer state and never
 * touches the editable body; the composer applies the value.
 */

import { useT } from '../../i18n'

export interface LinkPopoverProps {
  open: boolean
  text: string
  url: string
  error: boolean
  onText: (v: string) => void
  onUrl: (v: string) => void
  onApply: () => void
  onClose: () => void
}

export function LinkPopover(props: LinkPopoverProps): React.JSX.Element | null {
  const t = useT()
  if (!props.open) return null
  // ...existing popover markup, reading props instead of composer state
}
```

Replace the inline block in `Composer.tsx` with:

```tsx
<LinkPopover
  open={linkOpen}
  text={linkText}
  url={linkUrl}
  error={linkError}
  onText={setLinkText}
  onUrl={setLinkUrl}
  onApply={applyLink}
  onClose={() => setLinkOpen(false)}
/>
```

- [ ] **Step 4: Extract `ImagePopover`**

Same shape, minus the `text`/`onText` pair. Replace the inline block from Task 1 Step 6 with `<ImagePopover open={imageOpen} url={imageUrl} error={imageError} onUrl={setImageUrl} onApply={applyImage} onClose={() => setImageOpen(false)} />`.

- [ ] **Step 5: Verify**

Run: `npx vitest run && npx tsc --noEmit && npm run build`
Expected: 838 pass / 1 skipped, no type errors, build succeeds. **No test file was modified in this task** — confirm with `git status`.

- [ ] **Step 6: Commit**

```bash
git add src/renderer/src/components/compose/ src/renderer/src/components/Composer.tsx
git commit -m "$(cat <<'EOF'
refactor: extract compose popovers into components/compose

Composer.tsx owns every popover inline and is approaching 900 lines,
with four more pickers due. Move the link and image popovers and the
HTML escape helpers into components/compose/ behind controlled prop
interfaces. The composer stays the state owner and the only place that
touches bodyRef and format(). No behaviour change.

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 3: `compose_templates` migration and store

**Files:**
- Create: `src/main/store/compose_templates.ts`, `tests/compose-templates.test.ts`
- Modify: `src/main/store/db.ts`, `tests/db.test.ts`, `src/shared/types.ts`

**Interfaces:**
- Consumes: `DB` from `src/main/store/db`.
- Produces:
  - `ComposeTemplate { id: number; name: string; html: string; createdAt: number }` in `src/shared/types.ts`
  - `listTemplates(db: DB): ComposeTemplate[]` — newest first
  - `createTemplate(db: DB, name: string, html: string): ComposeTemplate`
  - `renameTemplate(db: DB, id: number, name: string): void`
  - `deleteTemplate(db: DB, id: number): void`

  Task 4 consumes all five.

- [ ] **Step 1: Write the failing test**

`tests/compose-templates.test.ts`:

```ts
// Tests: compose template store — CRUD over the compose_templates table.

import { expect, test } from 'vitest'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { ensureAdditiveTables, openDb } from '../src/main/store/db'
import {
  createTemplate,
  deleteTemplate,
  listTemplates,
  renameTemplate,
} from '../src/main/store/compose_templates'

test('createTemplate returns the stored row', () => {
  const db = openDb(':memory:')
  const row = createTemplate(db, 'Offerte', '<p>Beste</p>')
  expect(row.id).toBeGreaterThan(0)
  expect(row.name).toBe('Offerte')
  expect(row.html).toBe('<p>Beste</p>')
  expect(row.createdAt).toBeGreaterThan(0)
})

test('listTemplates returns newest first', () => {
  const db = openDb(':memory:')
  const a = createTemplate(db, 'A', '<p>a</p>')
  const b = createTemplate(db, 'B', '<p>b</p>')
  expect(listTemplates(db).map((r) => r.id)).toEqual([b.id, a.id])
})

test('listTemplates is empty on a fresh database', () => {
  expect(listTemplates(openDb(':memory:'))).toEqual([])
})

test('renameTemplate changes only the name', () => {
  const db = openDb(':memory:')
  const row = createTemplate(db, 'Oud', '<p>x</p>')
  renameTemplate(db, row.id, 'Nieuw')
  const [stored] = listTemplates(db)
  expect(stored.name).toBe('Nieuw')
  expect(stored.html).toBe('<p>x</p>')
})

test('deleteTemplate removes the row', () => {
  const db = openDb(':memory:')
  const row = createTemplate(db, 'Weg', '<p>x</p>')
  deleteTemplate(db, row.id)
  expect(listTemplates(db)).toEqual([])
})

test('reopening a database file carried from a sibling branch recreates the table', () => {
  // Must use a real file: the scenario is REOPENING a drifted database, and an
  // in-memory database cannot be reopened. The test must NOT call
  // ensureAdditiveTables itself — openDb wiring it in is the property under
  // test. Verified to fail with "no such table: compose_templates" when the
  // call is removed from openDb.
  const dir = mkdtempSync(join(tmpdir(), 'gmail-native-drift-'))
  const file = join(dir, 'mail.db')
  try {
    const first = openDb(file)
    // Simulate a database created on worktree-ai-assistant-spec, where
    // migration index 11 created ai_chats instead and left user_version at 12.
    first.exec('DROP TABLE compose_templates')
    first.exec('CREATE TABLE ai_chats (id INTEGER PRIMARY KEY)')
    first.pragma('user_version = 12')
    first.close()

    const second = openDb(file)
    expect(() => listTemplates(second)).not.toThrow()
    expect(listTemplates(second)).toEqual([])
    second.close()
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('ensureAdditiveTables is idempotent', () => {
  const db = openDb(':memory:')
  createTemplate(db, 'Behouden', '<p>x</p>')
  ensureAdditiveTables(db)
  ensureAdditiveTables(db)
  // Re-asserting must not drop or clear an existing table.
  expect(listTemplates(db).map((r) => r.name)).toEqual(['Behouden'])
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/compose-templates.test.ts`
Expected: FAIL — cannot find module `../src/main/store/compose_templates`.

- [ ] **Step 3: Add the migration**

Append to the `MIGRATIONS` array in `src/main/store/db.ts` (it currently holds 11 entries; this becomes index 11, bringing `user_version` to 12):

```ts
  `
  CREATE TABLE IF NOT EXISTS compose_templates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    html TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
  );
  `,
```

`IF NOT EXISTS` alone is **not sufficient** for the cross-branch case, and the first draft
of this plan wrongly claimed it was. `migrate()` is `for (let v = current; v < MIGRATIONS.length; v++)`,
so a database arriving at `user_version` 12 runs no migration at all — the `CREATE TABLE`
never executes and the table is simply absent. `IF NOT EXISTS` protects against re-running
a migration, never against a skipped one. This was reproduced against the shipped code as
`SqliteError: no such table: compose_templates`.

The working mechanism is the one this codebase already uses for version-independent schema,
`ensureAdditiveColumns` (`src/main/store/db.ts:206`), re-asserted on every `openDb`. Add the
table equivalent: hoist the DDL to a `COMPOSE_TEMPLATES_DDL` const shared by the migration
and a new `ensureAdditiveTables(db)`, and call it from `openDb` before `ensureAdditiveColumns`.

- [ ] **Step 4: Add the type**

In `src/shared/types.ts`, beside `DraftRow`:

```ts
export interface ComposeTemplate {
  id: number
  name: string
  html: string
  createdAt: number
}
```

- [ ] **Step 5: Write the store module**

`src/main/store/compose_templates.ts`:

```ts
/**
 * SQLite persistence for user-saved compose layouts (the `compose_templates`
 * table): list newest-first, create from the current message body, rename and
 * delete. Templates are global, not per-account — a layout is the user's own
 * boilerplate, not account state.
 */

import type { DB } from './db'
import type { ComposeTemplate } from '../../shared/types'

interface RawTemplate {
  id: number
  name: string
  html: string
  created_at: number
}

function toTemplate(r: RawTemplate): ComposeTemplate {
  return { id: r.id, name: r.name, html: r.html, createdAt: r.created_at }
}

export function listTemplates(db: DB): ComposeTemplate[] {
  const rows = db
    .prepare(`SELECT id, name, html, created_at FROM compose_templates ORDER BY id DESC`)
    .all() as RawTemplate[]
  return rows.map(toTemplate)
}

export function createTemplate(db: DB, name: string, html: string): ComposeTemplate {
  const info = db.prepare(`INSERT INTO compose_templates (name, html) VALUES (?, ?)`).run(name, html)
  const row = db
    .prepare(`SELECT id, name, html, created_at FROM compose_templates WHERE id = ?`)
    .get(info.lastInsertRowid) as RawTemplate
  return toTemplate(row)
}

export function renameTemplate(db: DB, id: number, name: string): void {
  db.prepare(`UPDATE compose_templates SET name = ? WHERE id = ?`).run(name, id)
}

export function deleteTemplate(db: DB, id: number): void {
  db.prepare(`DELETE FROM compose_templates WHERE id = ?`).run(id)
}
```

- [ ] **Step 6: Fix the version assertion the migration breaks**

`tests/db.test.ts` asserts `expect(db.pragma('user_version', { simple: true })).toBe(11)`. Change `11` to `12`. Also add `'compose_templates'` to the table-name list in the `openDb creates all tables` test.

This is the exact regression the spec warned about — a focused test run would have missed it.

- [ ] **Step 7: Run the full suite**

Run: `npx vitest run`
Expected: 845 pass / 1 skipped. If `db.test.ts` or a settings fixture fails, fix it now — do not proceed.

- [ ] **Step 8: Commit**

```bash
git add src/main/store/compose_templates.ts tests/compose-templates.test.ts \
        src/main/store/db.ts tests/db.test.ts src/shared/types.ts
git commit -m "$(cat <<'EOF'
feat: add compose template store

Add the compose_templates table and its CRUD module, backing user-saved
compose layouts. The DDL uses IF NOT EXISTS because another branch adds
a migration at the same index, so a database moved between branches can
sit at a user_version that skips this one.

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 4: Layout picker

**Files:**
- Create: `src/renderer/src/components/compose/templates.ts`, `tests/compose-layout.test.ts`, `src/renderer/src/components/compose/LayoutPicker.tsx`
- Modify: `src/renderer/src/App.tsx:1160`, `src/renderer/src/components/Composer.tsx`, `src/main/ipc.ts`, `src/renderer/src/api.ts`, both i18n files

**Interfaces:**
- Consumes: `listTemplates` / `createTemplate` / `renameTemplate` / `deleteTemplate`, `ComposeTemplate` (Task 3).
- Produces:
  - `SIGNATURE_ATTR = 'data-signature'`
  - `BuiltinTemplate { id: string; name: string; html: string }`
  - `builtinTemplates(t: TFunction): BuiltinTemplate[]` — bodies are localized, so the
    templates are built per call from the current locale, not a module constant.
  - `applyTemplate(currentBodyHtml: string, templateHtml: string): string`
  - IPC `templates:list` / `templates:create` / `templates:rename` / `templates:delete`
  - `api.listTemplates()`, `api.createTemplate(name, html)`, `api.renameTemplate(id, name)`, `api.deleteTemplate(id)`

- [ ] **Step 1: Write the failing test**

`tests/compose-layout.test.ts`:

```ts
// Tests: layout template application — body replaced, signature preserved.

import { expect, test } from 'vitest'
import { applyTemplate, builtinTemplates } from '../src/renderer/src/components/compose/templates'

// Identity translator: returns the key, so assertions can check that every
// text slot actually went through t() instead of being hardcoded.
const idT = (key: string): string => key

const SIG = '<div data-signature="1">Groet,<br>Luca</div>'

test('replaces the body and re-appends the marked signature', () => {
  const out = applyTemplate(`<p>oude tekst</p>${SIG}`, '<h1>Nieuw</h1>')
  expect(out).toContain('<h1>Nieuw</h1>')
  expect(out).not.toContain('oude tekst')
  expect(out).toContain('data-signature="1"')
  expect(out).toContain('Luca')
})

test('the signature ends up after the template', () => {
  const out = applyTemplate(`<p>oud</p>${SIG}`, '<h1>Nieuw</h1>')
  expect(out.indexOf('<h1>Nieuw</h1>')).toBeLessThan(out.indexOf('data-signature'))
})

test('replaces without re-appending when no marker is present', () => {
  const out = applyTemplate('<p>oud</p><div>Groet, Luca</div>', '<h1>Nieuw</h1>')
  expect(out).toBe('<h1>Nieuw</h1>')
})

test('handles an empty body', () => {
  expect(applyTemplate('', '<h1>Nieuw</h1>')).toBe('<h1>Nieuw</h1>')
})

test('every builtin template has an id, a name and non-empty html', () => {
  const templates = builtinTemplates(idT)
  expect(templates).toHaveLength(5)
  for (const tpl of templates) {
    expect(tpl.id).toBeTruthy()
    expect(tpl.name).toBeTruthy()
    expect(tpl.html.length).toBeGreaterThan(0)
  }
})

test('builtin templates reference no external resources', () => {
  for (const tpl of builtinTemplates(idT)) {
    expect(tpl.html).not.toMatch(/<img|<script|<link|@import|url\(/i)
  }
})

test('builtin template ids are unique', () => {
  const ids = builtinTemplates(idT).map((tpl) => tpl.id)
  expect(new Set(ids).size).toBe(ids.length)
})

test('every visible string in a builtin template comes from t()', () => {
  // With the identity translator every localized slot renders as its own key,
  // so any run of letters that is NOT a layout.* key is hardcoded copy.
  for (const tpl of builtinTemplates(idT)) {
    const textOnly = tpl.html.replace(/<[^>]*>/g, ' ')
    for (const word of textOnly.split(/\s+/).filter(Boolean)) {
      expect(word.startsWith('layout.')).toBe(true)
    }
  }
})

test('the picker name is localized too', () => {
  expect(builtinTemplates(idT).map((tpl) => tpl.name)).toEqual([
    'layout.business',
    'layout.announcement',
    'layout.newsletter',
    'layout.invitation',
    'layout.thanks',
  ])
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/compose-layout.test.ts`
Expected: FAIL — cannot find module `templates`.

- [ ] **Step 3: Write `templates.ts`**

`src/renderer/src/components/compose/templates.ts`. `applyTemplate` is a pure string
operation — no `DOMParser` — so it runs unchanged under Vitest's node environment:

```ts
/**
 * Built-in compose layouts and the pure body-replacement helper behind the
 * layout picker. Applying a layout replaces the message body but preserves a
 * signature marked with data-signature, so choosing a layout never silently
 * strips the user's sign-off. Templates use inline styles only — no external
 * images, fonts or stylesheets — so they survive Gmail's sanitizer.
 */

import type { TFunction } from '../../i18n'

export const SIGNATURE_ATTR = 'data-signature'

// Find the signature wrapper and its MATCHING close tag. A non-greedy regex
// would stop at the first </div>, truncating the nested-div markup real Gmail
// sendAs signatures use — and the damage would be invisible, because browsers
// auto-close the dangling tag so the composer still looks correct.
function extractSignatureBlock(html: string): string | null {
  const open = /<div\b[^>]*\bdata-signature="1"[^>]*>/i.exec(html)
  if (!open) return null
  const start = open.index
  const tag = /<\/?div\b[^>]*>/gi
  tag.lastIndex = start
  let depth = 0
  let m: RegExpExecArray | null
  while ((m = tag.exec(html)) !== null) {
    if (m[0][1] === '/') {
      depth--
      if (depth === 0) return html.slice(start, m.index + m[0].length)
    } else {
      depth++
    }
  }
  // Unbalanced markup (a hand-edited draft): keep everything from the wrapper
  // on rather than dropping the signature entirely.
  return html.slice(start)
}

export interface BuiltinTemplate {
  id: string
  name: string
  html: string
}

const FONT = 'font-family:Arial,sans-serif;color:#202124'

// Built per call rather than as a module constant: every visible string is
// localized, so the templates depend on the active locale. `t` is threaded in
// (TFunction from ../../i18n) to keep this module pure and testable.
export function builtinTemplates(t: TFunction): BuiltinTemplate[] {
  return [
    {
      id: 'business',
      name: t('layout.business'),
      html:
        `<div style="${FONT};font-size:14px;line-height:1.6">` +
        `<p>${t('layout.business.greeting')}</p><p><br></p><p><br></p>` +
        `<p>${t('layout.business.signoff')}</p></div>`,
    },
    {
      id: 'announcement',
      name: t('layout.announcement'),
      html:
        `<div style="${FONT}">` +
        `<h1 style="font-size:24px;margin:0 0 12px">${t('layout.announcement.heading')}</h1>` +
        `<p style="font-size:14px;line-height:1.6"><br></p>` +
        `<p style="font-size:14px;line-height:1.6"><br></p></div>`,
    },
    {
      id: 'newsletter',
      name: t('layout.newsletter'),
      html:
        `<div style="${FONT};max-width:600px">` +
        `<h2 style="font-size:20px;border-bottom:2px solid #1a73e8;padding-bottom:8px;margin:0 0 16px">` +
        `${t('layout.newsletter.heading')}</h2>` +
        `<h3 style="font-size:16px;margin:16px 0 4px">${t('layout.newsletter.section')}</h3>` +
        `<p style="font-size:14px;line-height:1.6;margin:0"><br></p>` +
        `<h3 style="font-size:16px;margin:16px 0 4px">${t('layout.newsletter.section')}</h3>` +
        `<p style="font-size:14px;line-height:1.6;margin:0"><br></p></div>`,
    },
    {
      id: 'invitation',
      name: t('layout.invitation'),
      html:
        `<div style="${FONT};text-align:center">` +
        `<h2 style="font-size:22px;margin:0 0 8px">${t('layout.invitation.heading')}</h2>` +
        `<p style="font-size:14px;margin:0 0 16px">${t('layout.invitation.details')}</p>` +
        `<p style="font-size:14px;line-height:1.6"><br></p></div>`,
    },
    {
      id: 'thanks',
      name: t('layout.thanks'),
      html:
        `<div style="${FONT};font-size:14px;line-height:1.6">` +
        `<p>${t('layout.thanks.greeting')}</p><p>${t('layout.thanks.body')}</p><p><br></p></div>`,
    },
  ]
}

// Replace the body with `templateHtml`, carrying over a marked signature. When
// no marker is found (an old draft, or a signature the user edited out of its
// wrapper) the body is replaced outright — guessing the boundary by matching
// text would be worse than losing the marker.
export function applyTemplate(currentBodyHtml: string, templateHtml: string): string {
  const signature = extractSignatureBlock(currentBodyHtml)
  return signature ? `${templateHtml}${signature}` : templateHtml
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run tests/compose-layout.test.ts`
Expected: PASS, 9 tests.

- [ ] **Step 5: Mark the signature at both insertion points**

`src/renderer/src/App.tsx:1160` — wrap the seeded signature:

```ts
  const newComposeSeed = (): ComposeSeed | null =>
    signatureHtml ? { html: `<br><br><div data-signature="1">${signatureHtml}</div>` } : null
```

`Composer.tsx` `insertSignature` — same wrapper:

```ts
  const insertSignature = (): void => {
    if (!signatureHtml) return
    bodyRef.current?.focus()
    format('insertHTML', `<br><div data-signature="1">${signatureHtml}</div>`)
    scheduleAutosave()
  }
```

- [ ] **Step 6: Add IPC and api wiring**

`src/main/ipc.ts`, beside the other store handlers:

```ts
  ipcMain.handle('templates:list', () => listTemplates(ctx.db))
  ipcMain.handle('templates:create', (_e, name: string, html: string) => createTemplate(ctx.db, name, html))
  ipcMain.handle('templates:rename', (_e, id: number, name: string) => renameTemplate(ctx.db, id, name))
  ipcMain.handle('templates:delete', (_e, id: number) => deleteTemplate(ctx.db, id))
```

`src/renderer/src/api.ts`, in the `api` object:

```ts
  listTemplates: () => invoke<ComposeTemplate[]>('templates:list'),
  createTemplate: (name: string, html: string) => invoke<ComposeTemplate>('templates:create', name, html),
  renameTemplate: (id: number, name: string) => invoke<void>('templates:rename', id, name),
  deleteTemplate: (id: number) => invoke<void>('templates:delete', id),
```

- [ ] **Step 7: Build `LayoutPicker.tsx`**

Props: `{ open: boolean; templates: ComposeTemplate[]; onApply: (html: string) => void; onSaveCurrent: (name: string) => void; onRename: (id: number, name: string) => void; onDelete: (id: number) => void; onClose: () => void }`.

Two tabs held in local `useState<'builtin' | 'saved'>('builtin')`:
- **Builtin** — grid of `builtinTemplates(t)`, each a button labelled `tpl.name`, calling `onApply(tpl.html)`. Call it inside the component so a locale switch re-renders localized templates.
- **Saved** — rows of `templates` with the name, an apply click, a rename affordance (inline input), and a delete button. Empty state: `t('layout.noSaved')`. A footer button "save current message as template" prompts for a name via an inline input (never `window.prompt` — it does not work in Electron, which is what Task 1 fixed) and calls `onSaveCurrent(name)`.

In `Composer.tsx`: `const [layoutOpen, setLayoutOpen] = useState(false)` and `const [templates, setTemplates] = useState<ComposeTemplate[]>([])`, loaded via `api.listTemplates()` when the picker opens. Wire the layout toolbar button (currently `Composer.tsx:777`, keep its new-feature dot) to toggle it, and:

```tsx
onApply={(html) => {
  if (bodyRef.current) bodyRef.current.innerHTML = applyTemplate(bodyRef.current.innerHTML, html)
  setLayoutOpen(false)
  scheduleAutosave()
}}
onSaveCurrent={(name) => {
  void api.createTemplate(name, bodyRef.current?.innerHTML ?? '').then((row) => setTemplates((ts) => [row, ...ts]))
}}
```

- [ ] **Step 8: Add i18n keys**

Both the picker chrome and the template bodies are localized. Add all of these to
**both** files — the identity-translator test in Step 1 fails if any template text is
hardcoded.

`nl.ts`:

```ts
  'layout.business': 'Zakelijk',
  'layout.business.greeting': 'Beste,',
  'layout.business.signoff': 'Met vriendelijke groet,',
  'layout.announcement': 'Aankondiging',
  'layout.announcement.heading': 'Aankondiging',
  'layout.newsletter': 'Nieuwsbrief',
  'layout.newsletter.heading': 'Nieuwsbrief',
  'layout.newsletter.section': 'Onderwerp',
  'layout.invitation': 'Uitnodiging',
  'layout.invitation.heading': 'Uitnodiging',
  'layout.invitation.details': 'Datum · Tijd · Locatie',
  'layout.thanks': 'Bedankt',
  'layout.thanks.greeting': 'Hallo,',
  'layout.thanks.body': 'Hartelijk dank.',
  'layout.builtinTab': 'Sjablonen',
  'layout.savedTab': 'Bewaard',
  'layout.noSaved': 'Nog geen bewaarde sjablonen',
  'layout.saveCurrent': 'Huidig bericht bewaren',
  'layout.templateName': 'Naam van sjabloon',
  'layout.rename': 'Hernoemen',
  'layout.delete': 'Verwijderen',
```

`en.ts`:

```ts
  'layout.business': 'Business',
  'layout.business.greeting': 'Dear,',
  'layout.business.signoff': 'Kind regards,',
  'layout.announcement': 'Announcement',
  'layout.announcement.heading': 'Announcement',
  'layout.newsletter': 'Newsletter',
  'layout.newsletter.heading': 'Newsletter',
  'layout.newsletter.section': 'Topic',
  'layout.invitation': 'Invitation',
  'layout.invitation.heading': 'Invitation',
  'layout.invitation.details': 'Date · Time · Location',
  'layout.thanks': 'Thank you',
  'layout.thanks.greeting': 'Hello,',
  'layout.thanks.body': 'Thank you very much.',
  'layout.builtinTab': 'Templates',
  'layout.savedTab': 'Saved',
  'layout.noSaved': 'No saved templates yet',
  'layout.saveCurrent': 'Save current message',
  'layout.templateName': 'Template name',
  'layout.rename': 'Rename',
  'layout.delete': 'Delete',
```

- [ ] **Step 9: Verify**

Run: `npx vitest run && npx tsc --noEmit && npm run build`
Expected: 858 pass / 1 skipped, no type errors, build succeeds.

- [ ] **Step 10: Commit**

```bash
git add src/renderer/src/components/compose/templates.ts tests/compose-layout.test.ts \
        src/renderer/src/components/compose/LayoutPicker.tsx src/renderer/src/components/Composer.tsx \
        src/renderer/src/App.tsx src/main/ipc.ts src/renderer/src/api.ts \
        src/renderer/src/i18n/nl.ts src/renderer/src/i18n/en.ts
git commit -m "$(cat <<'EOF'
feat: make the compose layout button work

Add a layout picker with five built-in inline-styled templates and the
user's own saved layouts, savable from the current message body.

Applying a layout replaces the body but preserves the signature. The
signature was previously unmarked in the DOM, so wrap it in a
data-signature block at both insertion points and carry that block over
on replace; when no marker is found the body is replaced outright
rather than guessing the boundary by matching text.

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 5: Labels submenu

Labels are applied by the outbox sender after the send is confirmed — `sendMessage` returns `{ id }`, which is what `messages.modify` needs. Applying them at compose time is impossible: the message does not exist yet.

**Files:**
- Create: `src/renderer/src/components/compose/LabelMenu.tsx`, `tests/sender-labels.test.ts`
- Modify: `src/shared/types.ts`, `src/main/sync/sender.ts`, `src/renderer/src/components/Composer.tsx`, both i18n files

**Interfaces:**
- Consumes: `ComposePayload` (`src/shared/types.ts:151`), `MessageSender` (`src/main/sync/sender.ts:15`).
- Produces: `ComposePayload.labelIds?: string[]`; `MessageSender.modifyMessage(id, addLabelIds, removeLabelIds): Promise<unknown>` — signature matches the existing `GmailClient.modifyMessage` at `src/main/gmail/client.ts:187`, so `clientFor` already satisfies it.

- [ ] **Step 1: Write the failing test**

`tests/sender-labels.test.ts`:

```ts
// Tests: the outbox sender applies compose-chosen labels after a confirmed send.

import { expect, test } from 'vitest'
import { openDb } from '../src/main/store/db'
import { enqueue } from '../src/main/store/outbox'
import { processOutbox } from '../src/main/sync/sender'
import type { ComposePayload } from '../src/shared/types'

function payload(over: Partial<ComposePayload> = {}): ComposePayload {
  return {
    from: 'me@example.com',
    to: ['you@example.com'],
    cc: [],
    bcc: [],
    subject: 'Hoi',
    text: 'hoi',
    html: '<p>hoi</p>',
    attachments: [],
    ...over,
  }
}

function fakeClient(over: Record<string, unknown> = {}) {
  const calls: { id: string; add: string[]; remove: string[] }[] = []
  return {
    calls,
    sendMessage: async () => ({ id: 'msg-1' }),
    deleteDraft: async () => ({}),
    modifyMessage: async (id: string, add: string[], remove: string[]) => {
      calls.push({ id, add, remove })
      return {}
    },
    ...over,
  }
}

test('applies the chosen labels to the sent message', async () => {
  const db = openDb(':memory:')
  db.prepare(`INSERT INTO accounts (id, email) VALUES (1, 'me@example.com')`).run()
  enqueue(db, 1, payload({ labelIds: ['Label_5', 'Label_9'] }))
  const client = fakeClient()
  await processOutbox(db, 1, client, () => {})
  expect(client.calls).toEqual([{ id: 'msg-1', add: ['Label_5', 'Label_9'], remove: [] }])
})

test('does not call modify when no labels were chosen', async () => {
  const db = openDb(':memory:')
  db.prepare(`INSERT INTO accounts (id, email) VALUES (1, 'me@example.com')`).run()
  enqueue(db, 1, payload())
  const client = fakeClient()
  await processOutbox(db, 1, client, () => {})
  expect(client.calls).toEqual([])
})

test('a failing modify does not re-queue the message', async () => {
  const db = openDb(':memory:')
  db.prepare(`INSERT INTO accounts (id, email) VALUES (1, 'me@example.com')`).run()
  enqueue(db, 1, payload({ labelIds: ['Label_5'] }))
  const client = fakeClient({
    modifyMessage: async () => {
      throw new Error('403')
    },
  })
  await expect(processOutbox(db, 1, client, () => {})).resolves.toBeUndefined()
  // The message is already accepted by Gmail; a retry would send a duplicate.
  const remaining = db.prepare(`SELECT state FROM outbox WHERE account_id = 1`).all() as { state: string }[]
  expect(remaining.every((r) => r.state === 'sent')).toBe(true)
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/sender-labels.test.ts`
Expected: FAIL — `labelIds` is not a `ComposePayload` property, and `modifyMessage` is not on `MessageSender`.

- [ ] **Step 3: Extend the payload and sender types**

`src/shared/types.ts`, in `ComposePayload` after `draftId?: string`:

```ts
  /** Labels chosen in the composer, applied after the send is confirmed. */
  labelIds?: string[]
```

`src/main/sync/sender.ts`, in `MessageSender`:

```ts
  modifyMessage(id: string, addLabelIds: string[], removeLabelIds: string[]): Promise<unknown>
```

- [ ] **Step 4: Apply labels after a confirmed send**

In `processOutbox`, capture the returned id and use it. Replace the send block:

```ts
    let sent = false
    let sentId: string | null = null
    try {
      const res = await client.sendMessage(toRawBase64Url(buildMime(item.payload)), item.payload.threadId)
      sent = true
      sentId = res.id
    } catch (e) {
      markFailed(db, item.id, String(e), now)
    }
    // A markSent failure must not re-queue: the message is already accepted by
    // Gmail, and a retry would send a duplicate.
    if (sent) markSent(db, item.id)
    // Same reasoning for labelling: the message is out. A failed modify costs
    // the label, not the mail, so it must never bubble out of the loop.
    const labelIds = item.payload.labelIds
    if (sent && sentId && labelIds && labelIds.length > 0) {
      await client.modifyMessage(sentId, labelIds, []).catch(() => {})
    }
```

- [ ] **Step 5: Run test to verify it passes**

Run: `npx vitest run tests/sender-labels.test.ts`
Expected: PASS, 3 tests.

- [ ] **Step 6: Build `LabelMenu.tsx`**

Props: `{ open: boolean; labels: LabelRow[]; selected: string[]; onToggle: (id: string) => void; onClose: () => void }`. Renders a scrollable checkbox list of user labels (filter `type === 'user'`), a check on each selected row, and an empty state `t('composer.noLabels')`.

In `Composer.tsx`: `const [labelIds, setLabelIds] = useState<string[]>(seed?.labelIds ?? [])`, load labels via `api.listLabels(accountId)`. Replace the dead greyed-out `<div>` in the more-options menu (currently `Composer.tsx:861-868`) with a button that opens `LabelMenu`, showing the selected count when non-zero. Include `labelIds` in `currentPayload()` so it reaches the outbox and is autosaved onto the draft.

- [ ] **Step 7: Add i18n keys**

`nl.ts`: `'composer.noLabels': 'Geen labels'`. `en.ts`: `'composer.noLabels': 'No labels'`. `composer.labels` already exists.

- [ ] **Step 8: Verify**

Run: `npx vitest run && npx tsc --noEmit && npm run build`
Expected: 861 pass / 1 skipped, no type errors, build succeeds.

- [ ] **Step 9: Commit**

```bash
git add src/renderer/src/components/compose/LabelMenu.tsx tests/sender-labels.test.ts \
        src/shared/types.ts src/main/sync/sender.ts src/renderer/src/components/Composer.tsx \
        src/renderer/src/i18n/nl.ts src/renderer/src/i18n/en.ts
git commit -m "$(cat <<'EOF'
feat: apply compose-chosen labels to the sent message

Turn the dead Labels row in the compose more-options menu into a real
checkbox submenu. The choice rides along on ComposePayload and is
applied by the outbox sender via messages.modify once the send is
confirmed — labels cannot be applied at compose time because the
message does not exist yet.

A failed modify is swallowed: the mail is already accepted by Gmail, so
retrying would duplicate it. The label is lost, not the message.

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 6: Drive scope and client

**Files:**
- Create: `src/main/drive/client.ts`, `tests/drive-client.test.ts`
- Modify: `src/main/auth/oauth.ts`, `src/main/ipc.ts`, `src/renderer/src/api.ts`, `src/shared/types.ts`

**Interfaces:**
- Consumes: `TokenSource` (`src/main/gmail/client.ts:24`), `scopeInsufficient` / `ScopeError` (`src/shared/scope.ts`), `providerFor` (`src/main/ipc.ts:140`).
- Produces:
  - `DriveFile { id: string; name: string; mimeType: string; modifiedTime: string; webViewLink: string; iconLink: string }` in `src/shared/types.ts`
  - `class DriveClient { constructor(tokens: TokenSource, fetchFn?: typeof fetch); listRecent(pageSize?: number): Promise<DriveFile[]>; search(query: string, pageSize?: number): Promise<DriveFile[]> }`
  - IPC `drive:listRecent` / `drive:search`, both returning `DriveFile[] | ScopeError`
  - `api.driveListRecent(accountId)`, `api.driveSearch(accountId, query)`

- [ ] **Step 1: Write the failing test**

`tests/drive-client.test.ts`:

```ts
// Tests: Drive REST client — query construction, field selection, escaping.

import { expect, test } from 'vitest'
import { DriveClient } from '../src/main/drive/client'
import type { DriveFile } from '../src/shared/types'

const FILE: DriveFile = {
  id: 'f1',
  name: 'Offerte.pdf',
  mimeType: 'application/pdf',
  modifiedTime: '2026-07-20T10:00:00.000Z',
  webViewLink: 'https://drive.google.com/file/d/f1/view',
  iconLink: 'https://drive-thirdparty.googleusercontent.com/16/pdf',
}

function stubFetch(capture: string[]) {
  return async (url: string | URL): Promise<Response> => {
    capture.push(String(url))
    return new Response(JSON.stringify({ files: [FILE] }), { status: 200 })
  }
}

const tokens = { getAccessToken: async () => 'tok' }

// URLSearchParams encodes a space as '+', and decodeURIComponent does NOT turn
// that back into a space. Read parameters through URL.searchParams, which
// applies form-decoding properly.
function param(url: string, key: string): string | null {
  return new URL(url).searchParams.get(key)
}

test('listRecent orders by modifiedTime descending', async () => {
  const urls: string[] = []
  const files = await new DriveClient(tokens, stubFetch(urls) as typeof fetch).listRecent(20)
  expect(files).toEqual([FILE])
  expect(param(urls[0], 'orderBy')).toBe('modifiedTime desc')
  expect(param(urls[0], 'pageSize')).toBe('20')
})

test('listRecent requests exactly the fields the picker renders', async () => {
  const urls: string[] = []
  await new DriveClient(tokens, stubFetch(urls) as typeof fetch).listRecent()
  const fields = param(urls[0], 'fields') ?? ''
  for (const f of ['id', 'name', 'mimeType', 'modifiedTime', 'webViewLink', 'iconLink']) {
    expect(fields).toContain(f)
  }
})

test('search builds a name-contains query', async () => {
  const urls: string[] = []
  await new DriveClient(tokens, stubFetch(urls) as typeof fetch).search('offerte')
  expect(param(urls[0], 'q')).toBe("name contains 'offerte' and trashed = false")
})

test('search escapes single quotes so the query cannot be broken out of', async () => {
  const urls: string[] = []
  await new DriveClient(tokens, stubFetch(urls) as typeof fetch).search("o'brien")
  expect(param(urls[0], 'q')).toBe("name contains 'o\\'brien' and trashed = false")
})

test('trashed files are excluded from a plain listing', async () => {
  const urls: string[] = []
  await new DriveClient(tokens, stubFetch(urls) as typeof fetch).listRecent()
  expect(param(urls[0], 'q')).toBe('trashed = false')
})

test('an api error surfaces its status', async () => {
  const failing = async (): Promise<Response> => new Response('nope', { status: 403 })
  await expect(new DriveClient(tokens, failing as typeof fetch).listRecent()).rejects.toMatchObject({ status: 403 })
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/drive-client.test.ts`
Expected: FAIL — cannot find module `../src/main/drive/client`.

- [ ] **Step 3: Add the type**

`src/shared/types.ts`:

```ts
export interface DriveFile {
  id: string
  name: string
  mimeType: string
  modifiedTime: string
  webViewLink: string
  iconLink: string
}
```

- [ ] **Step 4: Write the client**

`src/main/drive/client.ts`:

```ts
/**
 * Minimal Drive REST client for the compose "insert from Drive" picker: lists
 * recent files and searches by name, requesting only the fields the picker
 * renders. Read-only — the app never downloads, uploads or reshares a file;
 * inserting a Drive file writes a link into the message body.
 */

import type { TokenSource } from '../gmail/client'
import type { DriveFile } from '../../shared/types'

const BASE = 'https://www.googleapis.com/drive/v3/files'
const FIELDS = 'files(id,name,mimeType,modifiedTime,webViewLink,iconLink)'

export class DriveApiError extends Error {
  constructor(
    message: string,
    public status: number,
  ) {
    super(message)
  }
}

export class DriveClient {
  constructor(
    private tokens: TokenSource,
    private fetchFn: typeof fetch = fetch,
  ) {}

  private async list(params: Record<string, string>): Promise<DriveFile[]> {
    const token = await this.tokens.getAccessToken()
    const qs = new URLSearchParams({ fields: FIELDS, ...params })
    const url = `${BASE}?${qs.toString()}`
    const res = await this.fetchFn(url, { headers: { Authorization: `Bearer ${token}` } })
    if (!res.ok) throw new DriveApiError(await res.text(), res.status)
    const body = (await res.json()) as { files?: DriveFile[] }
    return body.files ?? []
  }

  listRecent(pageSize = 25): Promise<DriveFile[]> {
    return this.list({
      q: 'trashed = false',
      orderBy: 'modifiedTime desc',
      pageSize: String(pageSize),
    })
  }

  search(query: string, pageSize = 25): Promise<DriveFile[]> {
    // Drive query strings are single-quoted; a raw apostrophe would terminate
    // the literal early, so escape it.
    const escaped = query.replace(/\\/g, '\\\\').replace(/'/g, "\\'")
    return this.list({
      q: `name contains '${escaped}' and trashed = false`,
      pageSize: String(pageSize),
    })
  }
}
```

- [ ] **Step 5: Run test to verify it passes**

Run: `npx vitest run tests/drive-client.test.ts`
Expected: PASS, 6 tests.

- [ ] **Step 6: Add the scope**

`src/main/auth/oauth.ts`, append to `GMAIL_SCOPES`:

```ts
  'https://www.googleapis.com/auth/drive.readonly',
```

Read the comment above that array first — it explains that existing accounts keep tokens without the new scope until the user reconnects. That is exactly why the handlers below return a typed `ScopeError` instead of throwing.

- [ ] **Step 7: Add IPC handlers**

`src/main/ipc.ts`. Reuse the established scope-gap pattern from the settings handlers — `scopeInsufficient()` from `src/shared/scope.ts` detects Google's 403 insufficient-scope shape:

```ts
  const driveFor = (accountId: number): DriveClient => new DriveClient(providerFor(ctx, accountId))

  ipcMain.handle('drive:listRecent', async (_e, accountId: number) => {
    try {
      return await driveFor(accountId).listRecent()
    } catch (e) {
      if (scopeInsufficient(e)) return { scopeError: true }
      throw e
    }
  })

  ipcMain.handle('drive:search', async (_e, accountId: number, query: string) => {
    try {
      return await driveFor(accountId).search(query)
    } catch (e) {
      if (scopeInsufficient(e)) return { scopeError: true }
      throw e
    }
  })
```

`src/renderer/src/api.ts`:

```ts
  driveListRecent: (accountId: number) => invoke<DriveFile[] | ScopeError>('drive:listRecent', accountId),
  driveSearch: (accountId: number, query: string) => invoke<DriveFile[] | ScopeError>('drive:search', accountId, query),
```

- [ ] **Step 8: Verify**

Run: `npx vitest run && npx tsc --noEmit && npm run build`
Expected: 867 pass / 1 skipped, no type errors, build succeeds.

- [ ] **Step 9: Commit**

```bash
git add src/main/drive/client.ts tests/drive-client.test.ts src/main/auth/oauth.ts \
        src/main/ipc.ts src/renderer/src/api.ts src/shared/types.ts
git commit -m "$(cat <<'EOF'
feat: add read-only Drive client and scope

Add drive.readonly and a minimal Drive REST client that lists recent
files and searches by name, requesting only the fields the compose
picker renders. Search escapes apostrophes so a filename cannot break
out of Drive's single-quoted query syntax.

Accounts connected before this keep tokens without the scope, so the
IPC handlers return the existing typed ScopeError rather than throwing,
letting the renderer show the normal reconnect path.

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 7: Drive picker UI

**Files:**
- Create: `src/renderer/src/components/compose/driveChip.ts`, `tests/drive-chip.test.ts`, `src/renderer/src/components/compose/DrivePicker.tsx`
- Modify: `src/renderer/src/components/Composer.tsx`, both i18n files

**Interfaces:**
- Consumes: `DriveFile`, `api.driveListRecent`, `api.driveSearch` (Task 6); `escapeHtml` / `escapeAttr` (Task 2).
- Produces: `driveChipHtml(file: DriveFile): string`.

- [ ] **Step 1: Write the failing test**

`tests/drive-chip.test.ts`:

```ts
// Tests: Drive link chip markup — escaping and link hardening.

import { expect, test } from 'vitest'
import { driveChipHtml } from '../src/renderer/src/components/compose/driveChip'
import type { DriveFile } from '../src/shared/types'

const file: DriveFile = {
  id: 'f1',
  name: 'Offerte.pdf',
  mimeType: 'application/pdf',
  modifiedTime: '2026-07-20T10:00:00.000Z',
  webViewLink: 'https://drive.google.com/file/d/f1/view',
  iconLink: 'https://drive-thirdparty.googleusercontent.com/16/pdf',
}

test('links to the file and shows its name', () => {
  const html = driveChipHtml(file)
  expect(html).toContain('href="https://drive.google.com/file/d/f1/view"')
  expect(html).toContain('Offerte.pdf')
})

test('opens in a new context without leaking the opener', () => {
  const html = driveChipHtml(file)
  expect(html).toContain('target="_blank"')
  expect(html).toContain('rel="noopener noreferrer"')
})

test('escapes the file name', () => {
  const html = driveChipHtml({ ...file, name: '<script>alert(1)</script>.pdf' })
  expect(html).not.toContain('<script>')
  expect(html).toContain('&lt;script&gt;')
})

test('escapes quotes in the link so the attribute cannot be broken out of', () => {
  const html = driveChipHtml({ ...file, webViewLink: 'https://x/"onmouseover="alert(1)' })
  expect(html).not.toContain('"onmouseover="')
  expect(html).toContain('&quot;')
})

test('a non-https link is dropped rather than rendered', () => {
  expect(driveChipHtml({ ...file, webViewLink: 'javascript:alert(1)' })).toBe('')
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/drive-chip.test.ts`
Expected: FAIL — cannot find module `driveChip`.

- [ ] **Step 3: Write the chip builder**

`src/renderer/src/components/compose/driveChip.ts`:

```ts
/**
 * Builds the inline link chip inserted into the compose body when the user
 * picks a Drive file. A chip is a plain anchor — the app never attaches or
 * reshares the file, so recipients without access see Google's normal
 * request-access page. Pure.
 */

import type { DriveFile } from '../../../../shared/types'
import { escapeAttr, escapeHtml } from './escape'
import { normalizeWebUrl } from '../../../../shared/urls'

export function driveChipHtml(file: DriveFile): string {
  const href = normalizeWebUrl(file.webViewLink)
  if (!href) return ''
  return (
    `<a href="${escapeAttr(href)}" target="_blank" rel="noopener noreferrer" ` +
    `style="display:inline-block;padding:4px 10px;border:1px solid #dadce0;border-radius:16px;` +
    `font-size:13px;text-decoration:none;color:#1a73e8">${escapeHtml(file.name)}</a>`
  )
}
```

Note the relative depth: `driveChip.ts` sits at `src/renderer/src/components/compose/`, so `src/shared/` is four levels up.

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run tests/drive-chip.test.ts`
Expected: PASS, 5 tests.

- [ ] **Step 5: Build `DrivePicker.tsx`**

Props: `{ open: boolean; accountId: number; onInsert: (file: DriveFile) => void; onClose: () => void }`.

Local state: `query`, `files: DriveFile[]`, `loading`, `scopeError: boolean`. On open, call `api.driveListRecent(accountId)`. On query change, debounce ~250 ms and call `api.driveSearch`; an empty query falls back to `driveListRecent`. Guard every response with `isScopeError(res)` from `src/shared/scope.ts` and render `t('drive.reconnectNeeded')` when true. Rows show the file's `iconLink` (a 16px Google-hosted type icon, rendered with `referrerPolicy="no-referrer"`), its name, and a locale-formatted `modifiedTime`; clicking calls `onInsert(file)`.

In `Composer.tsx`, wrap the Drive button (currently `Composer.tsx:732`) in `<div className="relative flex flex-none">`, toggle `driveOpen`, and on insert:

```tsx
onInsert={(file) => {
  const html = driveChipHtml(file)
  if (html) {
    bodyRef.current?.focus()
    format('insertHTML', `${html}&nbsp;`)
    scheduleAutosave()
  }
  setDriveOpen(false)
}}
```

- [ ] **Step 6: Add i18n keys**

`nl.ts`: `'drive.searchPlaceholder': 'Zoeken in Drive'`, `'drive.recent': 'Recent'`, `'drive.noResults': 'Geen bestanden gevonden'`, `'drive.loading': 'Laden…'`, `'drive.reconnectNeeded': 'Verbind dit account opnieuw om Drive te gebruiken'`.

`en.ts`: `'Search Drive'`, `'Recent'`, `'No files found'`, `'Loading…'`, `'Reconnect this account to use Drive'`.

- [ ] **Step 7: Verify**

Run: `npx vitest run && npx tsc --noEmit && npm run build`
Expected: 872 pass / 1 skipped, no type errors, build succeeds.

- [ ] **Step 8: Commit**

```bash
git add src/renderer/src/components/compose/driveChip.ts tests/drive-chip.test.ts \
        src/renderer/src/components/compose/DrivePicker.tsx \
        src/renderer/src/components/Composer.tsx src/renderer/src/i18n/nl.ts src/renderer/src/i18n/en.ts
git commit -m "$(cat <<'EOF'
feat: make the compose Drive button work

Add a Drive file picker with recent files and debounced name search.
Inserting writes a link chip into the body — no download, no attachment
and no permission changes, matching Gmail's default. File names and
links are escaped, and a non-https link is dropped rather than
rendered.

Accounts without the new scope get a reconnect hint instead of an
error.

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 8: Calendar scope, free/busy client and slot maths

The pure slot maths is the highest-value test target in this plan. It splits in two so local-time and DST concerns live in one function and the interval arithmetic in another.

**Files:**
- Create: `src/main/calendar/freebusy.ts`, `tests/freebusy-slots.test.ts`
- Modify: `src/main/auth/oauth.ts`, `src/main/ipc.ts`, `src/renderer/src/api.ts`, `src/shared/types.ts`

**Interfaces:**
- Consumes: `TokenSource`, `scopeInsufficient` / `ScopeError`, `providerFor`.
- Produces:
  - `Interval { start: number; end: number }` (epoch ms) in `src/shared/types.ts`
  - `workdayWindows(nowMs: number, days: number, startHour: number, endHour: number): Interval[]`
  - `openSlots(windows: Interval[], busy: Interval[], slotMinutes: number): Interval[]`
  - `class FreeBusyClient { constructor(tokens: TokenSource, fetchFn?: typeof fetch); query(timeMin: number, timeMax: number): Promise<Interval[]> }`
  - IPC `calendar:openSlots` → `Interval[] | ScopeError`; `api.calendarOpenSlots(accountId)`

- [ ] **Step 1: Write the failing test**

`tests/freebusy-slots.test.ts`:

```ts
// Tests: free/busy slot maths — workday windows and busy-interval subtraction.

import { expect, test } from 'vitest'
import { openSlots, workdayWindows } from '../src/main/calendar/freebusy'
import type { Interval } from '../src/shared/types'

const H = 60 * 60 * 1000
const M = 60 * 1000

// A fixed Monday 08:00 UTC. Tests use UTC hours so they are timezone-stable.
const MON_08 = Date.UTC(2026, 6, 27, 8, 0, 0)

function win(startMs: number, hours: number): Interval {
  return { start: startMs, end: startMs + hours * H }
}

test('an empty calendar yields back-to-back slots across the window', () => {
  const slots = openSlots([win(MON_08, 2)], [], 30)
  expect(slots).toHaveLength(4)
  expect(slots[0]).toEqual({ start: MON_08, end: MON_08 + 30 * M })
  expect(slots[3]).toEqual({ start: MON_08 + 90 * M, end: MON_08 + 2 * H })
})

test('a busy block in the middle splits the window', () => {
  const busy = [{ start: MON_08 + 30 * M, end: MON_08 + 60 * M }]
  const slots = openSlots([win(MON_08, 2)], busy, 30)
  expect(slots).toEqual([
    { start: MON_08, end: MON_08 + 30 * M },
    { start: MON_08 + 60 * M, end: MON_08 + 90 * M },
    { start: MON_08 + 90 * M, end: MON_08 + 2 * H },
  ])
})

test('overlapping busy blocks are merged, not double-subtracted', () => {
  const busy = [
    { start: MON_08 + 30 * M, end: MON_08 + 90 * M },
    { start: MON_08 + 60 * M, end: MON_08 + 120 * M },
  ]
  expect(openSlots([win(MON_08, 3)], busy, 30)).toEqual([
    { start: MON_08, end: MON_08 + 30 * M },
    { start: MON_08 + 2 * H, end: MON_08 + 150 * M },
    { start: MON_08 + 150 * M, end: MON_08 + 3 * H },
  ])
})

test('adjacent busy blocks leave no phantom gap', () => {
  const busy = [
    { start: MON_08, end: MON_08 + 30 * M },
    { start: MON_08 + 30 * M, end: MON_08 + 60 * M },
  ]
  expect(openSlots([win(MON_08, 2)], busy, 30)).toEqual([
    { start: MON_08 + 60 * M, end: MON_08 + 90 * M },
    { start: MON_08 + 90 * M, end: MON_08 + 2 * H },
  ])
})

test('a fully busy window yields nothing', () => {
  expect(openSlots([win(MON_08, 2)], [win(MON_08, 2)], 30)).toEqual([])
})

test('a busy block covering the whole day yields nothing', () => {
  const allDay = [{ start: MON_08 - 8 * H, end: MON_08 + 16 * H }]
  expect(openSlots([win(MON_08, 2)], allDay, 30)).toEqual([])
})

test('a remainder shorter than the slot length is dropped', () => {
  const busy = [{ start: MON_08 + 40 * M, end: MON_08 + 2 * H }]
  expect(openSlots([win(MON_08, 2)], busy, 30)).toEqual([
    { start: MON_08, end: MON_08 + 30 * M },
  ])
})

test('busy blocks outside the window are ignored', () => {
  const busy = [{ start: MON_08 - 3 * H, end: MON_08 - 1 * H }]
  expect(openSlots([win(MON_08, 1)], busy, 30)).toHaveLength(2)
})

test('workdayWindows skips weekends', () => {
  // Friday 2026-07-31 06:00 UTC → next 4 days covers Sat and Sun.
  const fri = Date.UTC(2026, 6, 31, 6, 0, 0)
  const windows = workdayWindows(fri, 4, 9, 17)
  const days = windows.map((w) => new Date(w.start).getDay())
  expect(days).not.toContain(0)
  expect(days).not.toContain(6)
})

test('workdayWindows clips the first window when the day is already underway', () => {
  const midday = Date.UTC(2026, 6, 27, 12, 0, 0)
  const [first] = workdayWindows(midday, 1, 9, 17)
  expect(first.start).toBeGreaterThanOrEqual(midday)
})

test('workdayWindows drops a day that is already over', () => {
  // 20:00 local is past a 17:00 end, so today contributes no window.
  const evening = Date.UTC(2026, 6, 27, 20, 0, 0)
  const windows = workdayWindows(evening, 1, 9, 17)
  expect(windows.every((w) => w.end > evening)).toBe(true)
})

test('every produced window has positive length', () => {
  const windows = workdayWindows(Date.UTC(2026, 6, 27, 6, 0, 0), 7, 9, 17)
  expect(windows.length).toBeGreaterThan(0)
  for (const w of windows) expect(w.end).toBeGreaterThan(w.start)
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/freebusy-slots.test.ts`
Expected: FAIL — cannot find module `../src/main/calendar/freebusy`.

- [ ] **Step 3: Add the type**

`src/shared/types.ts`:

```ts
/** A half-open time range in epoch milliseconds: [start, end). */
export interface Interval {
  start: number
  end: number
}
```

- [ ] **Step 4: Write the module**

`src/main/calendar/freebusy.ts`:

```ts
/**
 * Free/busy lookup and the pure slot maths behind the compose "propose times"
 * picker. workdayWindows() turns "the next N workdays, 09:00-17:00 local" into
 * absolute intervals — the one place local time and DST are reasoned about —
 * and openSlots() subtracts busy intervals from those windows and chunks the
 * remainder into fixed-length slots. FreeBusyClient wraps the Calendar
 * freebusy.query endpoint. Read-only: nothing here creates or edits events.
 */

import type { TokenSource } from '../gmail/client'
import type { Interval } from '../../shared/types'

const BASE = 'https://www.googleapis.com/calendar/v3/freeBusy'
const DAY_MS = 24 * 60 * 60 * 1000

export class CalendarApiError extends Error {
  constructor(
    message: string,
    public status: number,
  ) {
    super(message)
  }
}

// Local-time working windows for the next `days` calendar days, weekends
// skipped and the first window clipped to `nowMs`. Building each window from a
// local Date (rather than adding fixed offsets) is what keeps this correct
// across a DST transition: 09:00 stays 09:00 wall-clock either side of it.
export function workdayWindows(
  nowMs: number,
  days: number,
  startHour: number,
  endHour: number,
): Interval[] {
  const out: Interval[] = []
  for (let i = 0; i < days; i++) {
    // Calendar-day arithmetic, not nowMs + i * DAY_MS: adding a fixed 24h
    // drifts across a DST transition, repeating one local date and dropping
    // the last day of the span (measured: 4 workdays instead of 5 in the EU
    // fall-back week when opened early in the day).
    const day = new Date(nowMs)
    day.setDate(day.getDate() + i)
    const weekday = day.getDay()
    if (weekday === 0 || weekday === 6) continue
    const start = new Date(day)
    start.setHours(startHour, 0, 0, 0)
    const end = new Date(day)
    end.setHours(endHour, 0, 0, 0)
    const from = Math.max(start.getTime(), nowMs)
    if (from < end.getTime()) out.push({ start: from, end: end.getTime() })
  }
  return out
}

// Merge overlapping/adjacent intervals so subtraction cannot double-count.
function merge(intervals: Interval[]): Interval[] {
  const sorted = [...intervals].sort((a, b) => a.start - b.start)
  const out: Interval[] = []
  for (const cur of sorted) {
    const last = out[out.length - 1]
    if (last && cur.start <= last.end) last.end = Math.max(last.end, cur.end)
    else out.push({ ...cur })
  }
  return out
}

// Subtract `busy` from each window, then chunk what is left into slots of
// `slotMinutes`. A trailing remainder shorter than a full slot is dropped —
// offering a 12-minute meeting is worse than offering nothing.
export function openSlots(windows: Interval[], busy: Interval[], slotMinutes: number): Interval[] {
  const slotMs = slotMinutes * 60 * 1000
  const blocked = merge(busy)
  const out: Interval[] = []
  for (const w of windows) {
    let cursor = w.start
    for (const b of blocked) {
      if (b.end <= cursor || b.start >= w.end) continue
      for (let s = cursor; s + slotMs <= Math.min(b.start, w.end); s += slotMs) {
        out.push({ start: s, end: s + slotMs })
      }
      cursor = Math.max(cursor, b.end)
    }
    for (let s = cursor; s + slotMs <= w.end; s += slotMs) {
      out.push({ start: s, end: s + slotMs })
    }
  }
  return out
}

export class FreeBusyClient {
  constructor(
    private tokens: TokenSource,
    private fetchFn: typeof fetch = fetch,
  ) {}

  async query(timeMin: number, timeMax: number): Promise<Interval[]> {
    const token = await this.tokens.getAccessToken()
    const res = await this.fetchFn(BASE, {
      method: 'POST',
      headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json' },
      body: JSON.stringify({
        timeMin: new Date(timeMin).toISOString(),
        timeMax: new Date(timeMax).toISOString(),
        items: [{ id: 'primary' }],
      }),
    })
    if (!res.ok) throw new CalendarApiError(await res.text(), res.status)
    const body = (await res.json()) as {
      calendars?: Record<string, { busy?: { start: string; end: string }[] }>
    }
    const busy = body.calendars?.primary?.busy ?? []
    return busy.map((b) => ({ start: Date.parse(b.start), end: Date.parse(b.end) }))
  }
}
```

- [ ] **Step 5: Run test to verify it passes**

Run: `npx vitest run tests/freebusy-slots.test.ts`
Expected: PASS, 12 tests. If a window test fails because the runner's local timezone puts the fixed UTC instant on a different weekday, adjust the fixture instant — do not weaken the assertion.

- [ ] **Step 6: Add the scope and IPC**

`src/main/auth/oauth.ts`, append:

```ts
  'https://www.googleapis.com/auth/calendar.readonly',
```

`src/main/ipc.ts`:

```ts
  ipcMain.handle('calendar:openSlots', async (_e, accountId: number) => {
    const now = Date.now()
    const windows = workdayWindows(now, 7, 9, 17)
    if (windows.length === 0) return []
    const timeMax = Math.max(...windows.map((w) => w.end))
    try {
      const busy = await new FreeBusyClient(providerFor(ctx, accountId)).query(now, timeMax)
      return openSlots(windows, busy, 30)
    } catch (e) {
      if (scopeInsufficient(e)) return { scopeError: true }
      throw e
    }
  })
```

`src/renderer/src/api.ts`:

```ts
  calendarOpenSlots: (accountId: number) => invoke<Interval[] | ScopeError>('calendar:openSlots', accountId),
```

- [ ] **Step 7: Verify**

Run: `npx vitest run && npx tsc --noEmit && npm run build`
Expected: 887 pass / 1 skipped, no type errors, build succeeds.

- [ ] **Step 8: Commit**

```bash
git add src/main/calendar/freebusy.ts tests/freebusy-slots.test.ts src/main/auth/oauth.ts \
        src/main/ipc.ts src/renderer/src/api.ts src/shared/types.ts
git commit -m "$(cat <<'EOF'
feat: add free/busy lookup and open-slot maths

Add calendar.readonly and the backend for compose "propose times":
workdayWindows turns the next seven workdays of local working hours
into absolute intervals, and openSlots merges busy blocks before
subtracting them so overlaps are not double-counted, dropping
remainders too short to be a real slot.

Local time lives in workdayWindows alone, which keeps 09:00 at 09:00
wall-clock across a DST transition.

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

### Task 9: Propose-times picker

**Files:**
- Create: `src/shared/calendarUrl.ts`, `tests/calendar-url.test.ts`, `src/renderer/src/components/compose/TimeSlotPicker.tsx`
- Modify: `src/renderer/src/components/Composer.tsx`, both i18n files

**Interfaces:**
- Consumes: `Interval`, `api.calendarOpenSlots` (Task 8); `escapeAttr` / `escapeHtml` (Task 2).
- Produces: `templateEventUrl(opts: { title: string; start: number; end: number }): string`.

- [ ] **Step 1: Write the failing test**

`tests/calendar-url.test.ts`:

```ts
// Tests: Google Calendar event-template URL construction.

import { expect, test } from 'vitest'
import { templateEventUrl } from '../src/shared/calendarUrl'

const START = Date.UTC(2026, 6, 27, 9, 0, 0)
const END = Date.UTC(2026, 6, 27, 9, 30, 0)

test('points at the calendar template action', () => {
  const url = templateEventUrl({ title: 'Overleg', start: START, end: END })
  expect(url.startsWith('https://calendar.google.com/calendar/render?')).toBe(true)
  expect(url).toContain('action=TEMPLATE')
})

test('formats the range as compact UTC timestamps', () => {
  const url = templateEventUrl({ title: 'Overleg', start: START, end: END })
  expect(decodeURIComponent(url)).toContain('dates=20260727T090000Z/20260727T093000Z')
})

test('encodes the title', () => {
  const url = templateEventUrl({ title: 'Overleg & koffie', start: START, end: END })
  expect(url).toContain('text=Overleg+%26+koffie')
})

test('a title with a hash or slash survives a round trip', () => {
  const title = 'Sprint #4 / review'
  const url = templateEventUrl({ title, start: START, end: END })
  expect(new URL(url).searchParams.get('text')).toBe(title)
})

test('an empty title is still a valid url', () => {
  expect(() => new URL(templateEventUrl({ title: '', start: START, end: END }))).not.toThrow()
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/calendar-url.test.ts`
Expected: FAIL — cannot find module `../src/shared/calendarUrl`.

- [ ] **Step 3: Write the builder**

`src/shared/calendarUrl.ts`:

```ts
/**
 * Builds Google Calendar "create event" template URLs for the time slots the
 * composer proposes. The recipient clicks one and lands on a prefilled event
 * form. Nothing is booked or held on the sender's calendar — see the design
 * spec's fidelity note. Pure.
 */

const RENDER = 'https://calendar.google.com/calendar/render'

// Calendar wants basic-format UTC: 20260727T090000Z.
function compactUtc(ms: number): string {
  return new Date(ms).toISOString().replace(/[-:]/g, '').replace(/\.\d{3}/, '')
}

export function templateEventUrl(opts: { title: string; start: number; end: number }): string {
  const params = new URLSearchParams({
    action: 'TEMPLATE',
    text: opts.title,
    dates: `${compactUtc(opts.start)}/${compactUtc(opts.end)}`,
  })
  return `${RENDER}?${params.toString()}`
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run tests/calendar-url.test.ts`
Expected: PASS, 5 tests.

- [ ] **Step 5: Build `TimeSlotPicker.tsx`**

Props: `{ open: boolean; accountId: number; onInsert: (slots: Interval[]) => void; onClose: () => void }`.

On open, call `api.calendarOpenSlots(accountId)`; guard with `isScopeError` and show `t('slots.reconnectNeeded')`. Group slots by local calendar day into columns, each slot a checkbox row labelled with `toLocaleTimeString` (hour + minute). Track `selected: Interval[]` locally. The footer shows the count and an Insert button, disabled at zero. Empty result renders `t('slots.none')`.

In `Composer.tsx`, wrap the Meet button (currently `Composer.tsx:788`) in `<div className="relative flex flex-none">`, toggle `slotsOpen`, and:

```tsx
onInsert={(slots) => {
  const title = subjectRef.current || t('composer.newMessage')
  const items = slots
    .map((s) => {
      const label = new Date(s.start).toLocaleString(undefined, {
        weekday: 'long',
        day: 'numeric',
        month: 'long',
        hour: '2-digit',
        minute: '2-digit',
      })
      const href = templateEventUrl({ title, start: s.start, end: s.end })
      return `<li><a href="${escapeAttr(href)}" target="_blank" rel="noopener noreferrer">${escapeHtml(label)}</a></li>`
    })
    .join('')
  bodyRef.current?.focus()
  format('insertHTML', `<p>${escapeHtml(t('slots.intro'))}</p><ul>${items}</ul>`)
  setSlotsOpen(false)
  scheduleAutosave()
}}
```

- [ ] **Step 6: Relabel the button and add i18n keys**

The button is no longer "set up a meeting". Replace `composer.setUpMeeting` with `composer.proposeTimes` in both locale files and at the button's `title`/`aria-label`.

`nl.ts`: `'composer.proposeTimes': 'Tijden voorstellen'`, `'slots.intro': 'Deze momenten schikken mij:'`, `'slots.none': 'Geen vrije momenten gevonden'`, `'slots.insert': 'Invoegen'`, `'slots.selected': 'geselecteerd'`, `'slots.loading': 'Agenda laden…'`, `'slots.reconnectNeeded': 'Verbind dit account opnieuw om je agenda te gebruiken'`.

`en.ts`: `'Propose times'`, `'These times work for me:'`, `'No free times found'`, `'Insert'`, `'selected'`, `'Loading calendar…'`, `'Reconnect this account to use your calendar'`.

- [ ] **Step 7: Verify the complete feature set**

Run: `npx vitest run && npx tsc --noEmit && npm run build`
Expected: 892 pass / 1 skipped, no type errors, build succeeds.

Then confirm no dead controls remain:

```bash
grep -n "visual parity" src/renderer/src/components/Composer.tsx
```

Expected: no matches.

- [ ] **Step 8: Commit**

```bash
git add src/shared/calendarUrl.ts tests/calendar-url.test.ts \
        src/renderer/src/components/compose/TimeSlotPicker.tsx \
        src/renderer/src/components/Composer.tsx src/renderer/src/i18n/nl.ts src/renderer/src/i18n/en.ts
git commit -m "$(cat <<'EOF'
feat: propose free times from the compose toolbar

Replace the inert meet button with a slot picker: read the account's
free/busy, offer the open slots grouped by day, and insert the chosen
ones as a list of prefilled Google Calendar links.

Gmail's own version books the slot server-side when a recipient clicks;
that needs a backend this app does not have, so slots are proposals
only and are not held or invalidated once someone accepts.

Co-Authored-By: Claude Opus 5 (1M context) <noreply@anthropic.com>
EOF
)"
```

---

## After the plan

Steps 1–5 need no reconnect. Tasks 6 and 8 each add a scope, so **after Task 9 the user must reconnect every account once** for Drive and propose-times to work. Until then those two pickers show their reconnect hint; everything else works untouched.

Remaining manual smoke for the user (cannot be automated here — Electron UI does not render under WSLg):

1. Insert photo — a bare host, a full https URL, and a `javascript:` address (must be refused).
2. Layout — apply a built-in template with a signature present; confirm the signature survives. Save the current message as a template, reopen compose, apply it.
3. Labels — pick two labels, send, confirm they appear on the sent message in Gmail.
4. Reconnect an account, then Drive — search, insert, confirm the chip links correctly.
5. Propose times — confirm the offered slots match a real calendar and a link opens a prefilled event.
