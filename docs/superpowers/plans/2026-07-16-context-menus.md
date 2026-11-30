# Right-click Context Menus Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add Gmail-style right-click context menus to user labels (in the sidebar) and to thread rows (in the list), plus a no-drag "share label to another account" action.

**Architecture:** One reusable, data-driven `ContextMenu` component renders a `MenuItem[]` at the cursor with submenu/checkbox/separator support. Pure *builder* functions in `lib/` turn a label or thread + action callbacks into that array (so they are unit-testable in the node test env). Label list/message-list visibility is wired through a new append-only DB migration, the Gmail client, the store, a dedicated `label:setVisibility` IPC, and the renderer API. The label "share" item reuses the already-merged cross-account copy backend (`previewLabelCopy`/`startLabelCopy`).

**Tech Stack:** Electron + React + TypeScript, Tailwind v4, better-sqlite3, Vitest (node environment, tests in `tests/**/*.test.ts`).

## Global Constraints

- **No new runtime dependencies.** Only `react`, `react-dom`, `better-sqlite3` are allowed (see `package.json`). Build menus from scratch with the existing custom dropdown pattern; icons are hand-rolled SVGs in `src/renderer/src/components/icons.tsx`.
- **Tests run in the node environment** (`vitest.config.ts`, `environment: 'node'`, `include: ['tests/**/*.test.ts']`). No jsdom / testing-library. Put testable logic in pure `lib/` modules and test those; do NOT write React-DOM render tests.
- **All user-visible strings go through i18n.** Add every new key to BOTH `src/renderer/src/i18n/en.ts` and `src/renderer/src/i18n/nl.ts`. Use `useT()` in components. Follow the `localizing-ui-strings` skill.
- **DB migrations are append-only.** Never edit a shipped migration in `src/main/store/db.ts`; append a new entry to the `MIGRATIONS` array (each entry bumps `user_version`).
- **Menus own Escape while open:** register the `keydown` handler in the capture phase and `stopPropagation()` so App's bubble-phase shortcut router never sees it (mirror `AccountSwitcher.tsx:67-84`).
- **Only USER labels get a context menu.** System folders (rendered by `folderRow` in `Sidebar.tsx`) are left untouched — this avoids Gmail's system-label edit/delete restrictions.
- **Commit style:** Conventional Commits, type-only, no scope (`feat: …`, `test: …`), imperative, under 72 chars.
- **Run the full suite with:** `npm test` (or a single file: `npx vitest run tests/<file>.test.ts`).

---

## File Structure

**New files:**
- `src/renderer/src/lib/contextMenu.ts` — `MenuItem` union, `flipMenuPosition()`, `menuNav()` reducer (pure; tested).
- `src/renderer/src/components/ContextMenu.tsx` — the rendering component + `useContextMenu()` hook (thin JSX wrapper; not unit-tested).
- `src/renderer/src/lib/labelMenu.ts` — `buildLabelMenu()` pure builder (tested).
- `src/renderer/src/lib/threadMenu.ts` — `buildThreadMenu()` pure builder (tested).
- `tests/context-menu-nav.test.ts`, `tests/context-menu-position.test.ts`, `tests/label-menu.test.ts`, `tests/thread-menu.test.ts`, `tests/label-visibility-store.test.ts`.

**Modified files:**
- `src/main/store/db.ts` — append visibility-columns migration.
- `src/main/gmail/api-types.ts` — visibility fields on `GmailApiLabel` / new `GmailLabelPatch`.
- `src/main/gmail/client.ts` — map visibility in `listLabels`; carry it in `updateLabel`.
- `src/main/store/labels.ts` — persist + read visibility, compute `unreadCount`.
- `src/shared/types.ts` — extend `LabelRow`.
- `src/main/ipc.ts` — add `label:setVisibility` handler.
- `src/renderer/src/api.ts` — add `updateLabelVisibility`.
- `src/renderer/src/components/icons.tsx` — add `Folder`, `Search`, `Tag` icons.
- `src/renderer/src/components/Sidebar.tsx` — attach the label context menu; honor visibility in rendering.
- `src/renderer/src/components/ThreadList.tsx` — attach the thread context menu.
- `src/renderer/src/App.tsx` — new/parameterized action helpers; pass them down.
- `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts` — new strings.

---

## Phase 0 — Reusable ContextMenu primitive

### Task 0.1: `MenuItem` model + positioning + keyboard nav (pure)

**Files:**
- Create: `src/renderer/src/lib/contextMenu.ts`
- Test: `tests/context-menu-position.test.ts`, `tests/context-menu-nav.test.ts`

**Interfaces:**
- Produces:
  - `type MenuItem` (discriminated union: `action` | `check` | `submenu` | `separator`).
  - `flipMenuPosition(cursorX, cursorY, menuW, menuH, viewW, viewH): { left: number; top: number }`
  - `selectableIndices(items: MenuItem[]): number[]`
  - `menuNav(items: MenuItem[], active: number, key: 'ArrowDown' | 'ArrowUp' | 'Home' | 'End'): number`

- [ ] **Step 1: Write the failing tests**

```ts
// tests/context-menu-position.test.ts
import { describe, it, expect } from 'vitest'
import { flipMenuPosition } from '../src/renderer/src/lib/contextMenu'

describe('flipMenuPosition', () => {
  it('opens at the cursor when it fits', () => {
    expect(flipMenuPosition(100, 100, 200, 300, 1000, 800)).toEqual({ left: 100, top: 100 })
  })
  it('flips left when it would overflow the right edge', () => {
    // 900 + 200 = 1100 > 1000 -> left = 900 - 200
    expect(flipMenuPosition(900, 100, 200, 300, 1000, 800)).toEqual({ left: 700, top: 100 })
  })
  it('flips up when it would overflow the bottom edge', () => {
    // 700 + 300 = 1000 > 800 -> top = 700 - 300
    expect(flipMenuPosition(100, 700, 200, 300, 1000, 800)).toEqual({ left: 100, top: 400 })
  })
  it('never positions above/left of zero', () => {
    expect(flipMenuPosition(10, 10, 200, 300, 100, 100)).toEqual({ left: 0, top: 0 })
  })
})
```

```ts
// tests/context-menu-nav.test.ts
import { describe, it, expect } from 'vitest'
import { menuNav, selectableIndices, type MenuItem } from '../src/renderer/src/lib/contextMenu'

const items: MenuItem[] = [
  { kind: 'action', id: 'a', label: 'A', onSelect: () => {} },
  { kind: 'separator' },
  { kind: 'action', id: 'b', label: 'B', onSelect: () => {} },
  { kind: 'submenu', id: 'c', label: 'C', items: [] },
]

describe('menu keyboard navigation', () => {
  it('lists only selectable indices (skips separators)', () => {
    expect(selectableIndices(items)).toEqual([0, 2, 3])
  })
  it('ArrowDown moves to the next selectable item, skipping separators', () => {
    expect(menuNav(items, 0, 'ArrowDown')).toBe(2)
  })
  it('ArrowDown wraps from the last selectable to the first', () => {
    expect(menuNav(items, 3, 'ArrowDown')).toBe(0)
  })
  it('ArrowUp wraps from the first selectable to the last', () => {
    expect(menuNav(items, 0, 'ArrowUp')).toBe(3)
  })
  it('Home/End jump to first/last selectable', () => {
    expect(menuNav(items, 2, 'Home')).toBe(0)
    expect(menuNav(items, 0, 'End')).toBe(3)
  })
  it('from no active selection (-1) ArrowDown selects the first', () => {
    expect(menuNav(items, -1, 'ArrowDown')).toBe(0)
  })
})
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `npx vitest run tests/context-menu-position.test.ts tests/context-menu-nav.test.ts`
Expected: FAIL — `Cannot find module '../src/renderer/src/lib/contextMenu'`.

- [ ] **Step 3: Write the implementation**

```ts
// src/renderer/src/lib/contextMenu.ts
import type { ReactNode } from 'react'

export type MenuItem =
  | { kind: 'action'; id: string; label: string; icon?: ReactNode; disabled?: boolean; danger?: boolean; onSelect: () => void }
  | { kind: 'check'; id: string; label: string; checked: boolean; disabled?: boolean; onSelect: () => void }
  | { kind: 'submenu'; id: string; label: string; icon?: ReactNode; disabled?: boolean; items: MenuItem[] }
  | { kind: 'separator' }

// A section header row that is rendered but never focusable/selectable.
// Modeled as a distinct helper so builders can group radio-style items
// ("In label list", "In message list") without a real menu action.
export type MenuEntry = MenuItem | { kind: 'header'; id: string; label: string }

/** Clamp a menu to the viewport: open at the cursor, flip when it would overflow. */
export function flipMenuPosition(
  cursorX: number,
  cursorY: number,
  menuW: number,
  menuH: number,
  viewW: number,
  viewH: number,
): { left: number; top: number } {
  let left = cursorX
  let top = cursorY
  if (left + menuW > viewW) left = cursorX - menuW
  if (top + menuH > viewH) top = cursorY - menuH
  if (left < 0) left = 0
  if (top < 0) top = 0
  return { left, top }
}

function isSelectable(item: MenuEntry): boolean {
  return item.kind === 'action' || item.kind === 'check' || item.kind === 'submenu'
}

export function selectableIndices(items: MenuEntry[]): number[] {
  const out: number[] = []
  items.forEach((it, i) => {
    if (isSelectable(it) && !('disabled' in it && it.disabled)) out.push(i)
  })
  return out
}

/** Move the active index across selectable rows, wrapping at both ends. */
export function menuNav(
  items: MenuEntry[],
  active: number,
  key: 'ArrowDown' | 'ArrowUp' | 'Home' | 'End',
): number {
  const sel = selectableIndices(items)
  if (sel.length === 0) return -1
  if (key === 'Home') return sel[0]
  if (key === 'End') return sel[sel.length - 1]
  const pos = sel.indexOf(active)
  if (key === 'ArrowDown') return pos === -1 || pos === sel.length - 1 ? sel[0] : sel[pos + 1]
  // ArrowUp
  return pos === -1 || pos === 0 ? sel[sel.length - 1] : sel[pos - 1]
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `npx vitest run tests/context-menu-position.test.ts tests/context-menu-nav.test.ts`
Expected: PASS (10 tests).

- [ ] **Step 5: Commit**

```bash
git add src/renderer/src/lib/contextMenu.ts tests/context-menu-position.test.ts tests/context-menu-nav.test.ts
git commit -m "feat: add context-menu model, positioning and keyboard nav"
```

---

### Task 0.2: `ContextMenu` component + `useContextMenu` hook

**Files:**
- Create: `src/renderer/src/components/ContextMenu.tsx`

**Interfaces:**
- Consumes: `MenuItem`, `MenuEntry`, `flipMenuPosition`, `menuNav`, `selectableIndices` from `lib/contextMenu`.
- Produces:
  - `useContextMenu(): { open: (e: { clientX: number; clientY: number; preventDefault: () => void }, items: MenuEntry[]) => void; menu: ReactNode }`
  - `ContextMenu` (internal; rendered by the hook).

This is a thin JSX wrapper over the tested pure logic — no dedicated unit test (node env has no DOM). Verify visually during the Phase 5 smoke.

- [ ] **Step 1: Write the component**

```tsx
// src/renderer/src/components/ContextMenu.tsx
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Check, ChevronDown } from './icons'
import { flipMenuPosition, menuNav, selectableIndices, type MenuEntry } from '../lib/contextMenu'

interface OpenState { x: number; y: number; items: MenuEntry[] }

export function useContextMenu(): {
  open: (e: { clientX: number; clientY: number; preventDefault: () => void }, items: MenuEntry[]) => void
  menu: ReactNode
} {
  const [state, setState] = useState<OpenState | null>(null)
  const open = useCallback(
    (e: { clientX: number; clientY: number; preventDefault: () => void }, items: MenuEntry[]) => {
      e.preventDefault()
      setState({ x: e.clientX, y: e.clientY, items })
    },
    [],
  )
  const menu = state ? <ContextMenu {...state} onClose={() => setState(null)} /> : null
  return { open, menu }
}

function ContextMenu({ x, y, items, onClose }: OpenState & { onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null)
  const [pos, setPos] = useState<{ left: number; top: number }>({ left: x, top: y })
  const [active, setActive] = useState(-1)
  const [openSub, setOpenSub] = useState<number | null>(null)

  // Measure after mount, then clamp/flip into the viewport.
  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    const r = el.getBoundingClientRect()
    setPos(flipMenuPosition(x, y, r.width, r.height, window.innerWidth, window.innerHeight))
  }, [x, y])

  useEffect(() => {
    const onOutside = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose()
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation()
        onClose()
        return
      }
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Home' || e.key === 'End') {
        e.preventDefault()
        setActive((a) => menuNav(items, a, e.key as 'ArrowDown'))
      }
    }
    // 'mousedown' closes on any outside press; capture-phase Escape so the
    // global shortcut router never sees it (mirrors AccountSwitcher).
    document.addEventListener('mousedown', onOutside)
    document.addEventListener('keydown', onKey, { capture: true })
    document.addEventListener('contextmenu', onOutside)
    return () => {
      document.removeEventListener('mousedown', onOutside)
      document.removeEventListener('keydown', onKey, { capture: true })
      document.removeEventListener('contextmenu', onOutside)
    }
  }, [items, onClose])

  const runAndClose = (fn: () => void) => {
    fn()
    onClose()
  }

  return (
    <div className="fixed inset-0 z-50" onContextMenu={(e) => e.preventDefault()}>
      <div
        ref={ref}
        className="menu-in absolute min-w-[220px] overflow-visible rounded-xl border border-[var(--hairline-strong)] bg-[var(--surface)] py-1.5 text-[13px] shadow-lg"
        style={{ left: pos.left, top: pos.top }}
        role="menu"
      >
        {items.map((it, i) => {
          if (it.kind === 'separator') return <div key={`sep-${i}`} className="my-1 h-px bg-[var(--hairline)]" />
          if (it.kind === 'header')
            return (
              <div key={it.id} className="px-4 pt-2 pb-0.5 text-[11px] font-medium tracking-wide text-[var(--text-2)] uppercase">
                {it.label}
              </div>
            )
          const disabled = 'disabled' in it && it.disabled
          const rowClass = `flex w-full items-center gap-3 px-4 py-1.5 text-left ${
            disabled ? 'opacity-40' : 'hover:bg-[var(--surface-raised)]'
          } ${active === i ? 'bg-[var(--surface-raised)]' : ''} ${it.kind === 'action' && it.danger ? 'text-[#d93025]' : 'text-[var(--text-1)]'}`

          if (it.kind === 'submenu')
            return (
              <div key={it.id} className="relative" onMouseEnter={() => setOpenSub(i)} onMouseLeave={() => setOpenSub(null)}>
                <button type="button" disabled={disabled} className={rowClass}>
                  <span className="flex w-4 shrink-0 justify-center">{it.icon}</span>
                  <span className="flex-1">{it.label}</span>
                  <ChevronDown size={14} className="-rotate-90 text-[var(--text-2)]" />
                </button>
                {openSub === i && !disabled && (
                  <div className="menu-in absolute top-0 left-full min-w-[200px] overflow-hidden rounded-xl border border-[var(--hairline-strong)] bg-[var(--surface)] py-1.5 shadow-lg">
                    {it.items.map((sub, si) => {
                      if (sub.kind === 'separator') return <div key={`ssep-${si}`} className="my-1 h-px bg-[var(--hairline)]" />
                      const sd = 'disabled' in sub && sub.disabled
                      if (sub.kind === 'submenu' || sub.kind === 'header') return null
                      return (
                        <button
                          key={sub.id}
                          type="button"
                          disabled={sd}
                          onClick={() => runAndClose(sub.onSelect)}
                          className={`flex w-full items-center gap-2 px-4 py-1.5 text-left ${sd ? 'opacity-40' : 'hover:bg-[var(--surface-raised)]'} text-[var(--text-1)]`}
                        >
                          <span className="flex w-4 shrink-0 justify-center">
                            {sub.kind === 'check' && sub.checked ? <Check size={14} /> : sub.kind === 'action' ? sub.icon : null}
                          </span>
                          <span className="flex-1">{sub.label}</span>
                        </button>
                      )
                    })}
                  </div>
                )}
              </div>
            )

          return (
            <button
              key={it.id}
              type="button"
              disabled={disabled}
              onMouseEnter={() => setActive(i)}
              onClick={() => !disabled && runAndClose(it.onSelect)}
              className={rowClass}
            >
              <span className="flex w-4 shrink-0 justify-center">
                {it.kind === 'check' && it.checked ? <Check size={14} /> : it.kind === 'action' ? it.icon : null}
              </span>
              <span className="flex-1">{it.label}</span>
            </button>
          )
        })}
      </div>
    </div>
  )
}
```

- [ ] **Step 2: Type-check**

Run: `npx tsc --noEmit -p tsconfig.json` (or the project's `npm run typecheck` if present — check `package.json` scripts)
Expected: no errors from `ContextMenu.tsx` (it references `Check`/`ChevronDown`, both already exported by `icons.tsx`).

- [ ] **Step 3: Commit**

```bash
git add src/renderer/src/components/ContextMenu.tsx
git commit -m "feat: add ContextMenu component and useContextMenu hook"
```

---

## Phase 1 — Label visibility backend

### Task 1.1: DB migration + types + client + store for label visibility

**Files:**
- Modify: `src/main/store/db.ts` (append migration after `transfers_dedupe`, ~line 146)
- Modify: `src/main/gmail/api-types.ts:58-68`
- Modify: `src/main/gmail/client.ts:127-138`
- Modify: `src/main/store/labels.ts` (whole file)
- Modify: `src/shared/types.ts:58-64` (`LabelRow`)
- Test: `tests/label-visibility-store.test.ts`

**Interfaces:**
- Produces:
  - `type LabelListVisibility = 'labelShow' | 'labelShowIfUnread' | 'labelHide'`
  - `type MessageListVisibility = 'show' | 'hide'`
  - `LabelRow` gains `labelListVisibility: LabelListVisibility`, `messageListVisibility: MessageListVisibility`, `unreadCount: number`.
  - `GmailApiLabel` gains optional `labelListVisibility?`, `messageListVisibility?`, `messagesUnread?`.
  - `client.updateLabel(id, body: GmailLabelPatch)` where `GmailLabelPatch` allows partial name/color/visibility.

- [ ] **Step 1: Write the failing test**

```ts
// tests/label-visibility-store.test.ts
import { describe, it, expect, beforeEach } from 'vitest'
import Database from 'better-sqlite3'
import { migrate } from '../src/main/store/db'
import { replaceLabels, listLabelRows, setLabelVisibility } from '../src/main/store/labels'

function makeDb() {
  const db = new Database(':memory:')
  db.pragma('foreign_keys = ON')
  migrate(db)
  db.prepare(`INSERT INTO accounts (id, email) VALUES (1, 'a@x.nl')`).run()
  return db
}

describe('label visibility + unread count in the store', () => {
  let db: ReturnType<typeof makeDb>
  beforeEach(() => {
    db = makeDb()
  })

  it('defaults visibility to show/labelShow when Gmail omits the fields', () => {
    replaceLabels(db, 1, [{ id: 'L1', name: 'Work', type: 'user' }])
    const [row] = listLabelRows(db, 1)
    expect(row.labelListVisibility).toBe('labelShow')
    expect(row.messageListVisibility).toBe('show')
  })

  it('persists visibility coming from Gmail', () => {
    replaceLabels(db, 1, [
      { id: 'L1', name: 'Work', type: 'user', labelListVisibility: 'labelHide', messageListVisibility: 'hide' },
    ])
    const [row] = listLabelRows(db, 1)
    expect(row.labelListVisibility).toBe('labelHide')
    expect(row.messageListVisibility).toBe('hide')
  })

  it('setLabelVisibility updates a single label without a resync', () => {
    replaceLabels(db, 1, [{ id: 'L1', name: 'Work', type: 'user' }])
    setLabelVisibility(db, 1, 'L1', 'labelShowIfUnread', 'hide')
    const [row] = listLabelRows(db, 1)
    expect(row.labelListVisibility).toBe('labelShowIfUnread')
    expect(row.messageListVisibility).toBe('hide')
  })

  it('replaceLabels preserves locally-set visibility on re-sync (Gmail omits the field)', () => {
    replaceLabels(db, 1, [{ id: 'L1', name: 'Work', type: 'user' }])
    setLabelVisibility(db, 1, 'L1', 'labelHide', 'hide')
    // A later sync where Gmail returns no visibility must not clobber it back to defaults.
    replaceLabels(db, 1, [{ id: 'L1', name: 'Work', type: 'user' }])
    const [row] = listLabelRows(db, 1)
    expect(row.labelListVisibility).toBe('labelHide')
  })

  it('computes unreadCount from unread threads carrying the label', () => {
    replaceLabels(db, 1, [{ id: 'L1', name: 'Work', type: 'user' }])
    db.prepare(`INSERT INTO threads (account_id, id, unread, label_ids) VALUES (1, 't1', 1, '["L1"]')`).run()
    db.prepare(`INSERT INTO threads (account_id, id, unread, label_ids) VALUES (1, 't2', 0, '["L1"]')`).run()
    const [row] = listLabelRows(db, 1)
    expect(row.count).toBe(2)
    expect(row.unreadCount).toBe(1)
  })
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/label-visibility-store.test.ts`
Expected: FAIL — `setLabelVisibility` not exported / columns missing / `labelListVisibility` undefined.

- [ ] **Step 3a: Append the migration** in `src/main/store/db.ts`, immediately after the `transfers_dedupe` entry (the current last array element, ~line 146), inside the `MIGRATIONS` array:

```ts
  `
  ALTER TABLE labels ADD COLUMN label_list_visibility TEXT;
  ALTER TABLE labels ADD COLUMN message_list_visibility TEXT;
  `,
```

- [ ] **Step 3b: Extend types** in `src/main/gmail/api-types.ts` — replace the `GmailApiLabel` / `GmailLabelBody` block (lines 58-68) with:

```ts
export type LabelListVisibility = 'labelShow' | 'labelShowIfUnread' | 'labelHide'
export type MessageListVisibility = 'show' | 'hide'

export interface GmailApiLabel {
  id: string
  name: string
  type: 'system' | 'user'
  color?: { backgroundColor: string; textColor: string }
  labelListVisibility?: LabelListVisibility
  messageListVisibility?: MessageListVisibility
}

// Body for labels.create (name required) — unchanged shape, kept for createLabel.
export interface GmailLabelBody {
  name: string
  color?: { backgroundColor: string; textColor: string }
}

// Body for labels.patch — every field optional (Gmail merges provided fields).
export interface GmailLabelPatch {
  name?: string
  color?: { backgroundColor: string; textColor: string }
  labelListVisibility?: LabelListVisibility
  messageListVisibility?: MessageListVisibility
}
```

- [ ] **Step 3c: Update the client** in `src/main/gmail/client.ts`. Change the `updateLabel` signature (line 136-138) to accept the patch body, and import `GmailLabelPatch`:

At the top import (find the existing `GmailApiLabel, GmailLabelBody` import) add `GmailLabelPatch`. Then:

```ts
  updateLabel(id: string, body: GmailLabelPatch): Promise<GmailApiLabel> {
    return this.request('PATCH', `/labels/${id}`, body)
  }
```

`listLabels` (lines 127-130) already returns the raw `GmailApiLabel[]` from Gmail, which now includes `labelListVisibility`/`messageListVisibility` in its type — no code change needed there beyond the type (the Gmail API already returns these fields).

- [ ] **Step 3d: Rewrite the store** `src/main/store/labels.ts` in full:

```ts
import type { DB } from './db'
import type { GmailApiLabel, LabelListVisibility, MessageListVisibility } from '../gmail/api-types'
import type { LabelRow } from '../../shared/types'

function normList(v: string | null): LabelListVisibility {
  return v === 'labelHide' || v === 'labelShowIfUnread' ? v : 'labelShow'
}
function normMsg(v: string | null): MessageListVisibility {
  return v === 'hide' ? 'hide' : 'show'
}

export function replaceLabels(db: DB, accountId: number, labels: GmailApiLabel[]): void {
  // COALESCE keeps any locally-set visibility when Gmail omits the field on a
  // later sync (Gmail only returns non-default visibility for some labels).
  const upsert = db.prepare(
    `INSERT INTO labels (account_id, id, name, type, color, label_list_visibility, message_list_visibility)
     VALUES (?, ?, ?, ?, ?, ?, ?)
     ON CONFLICT(account_id, id) DO UPDATE SET
       name = excluded.name,
       type = excluded.type,
       color = excluded.color,
       label_list_visibility = COALESCE(excluded.label_list_visibility, labels.label_list_visibility),
       message_list_visibility = COALESCE(excluded.message_list_visibility, labels.message_list_visibility)`,
  )
  db.transaction(() => {
    for (const l of labels)
      upsert.run(
        accountId,
        l.id,
        l.name,
        l.type,
        l.color?.backgroundColor ?? null,
        l.labelListVisibility ?? null,
        l.messageListVisibility ?? null,
      )
    const keep = JSON.stringify(labels.map((l) => l.id))
    db.prepare(`DELETE FROM labels WHERE account_id = ? AND id NOT IN (SELECT value FROM json_each(?))`).run(accountId, keep)
  })()
}

export function setLabelVisibility(
  db: DB,
  accountId: number,
  labelId: string,
  labelList: LabelListVisibility,
  messageList: MessageListVisibility,
): void {
  db.prepare(
    `UPDATE labels SET label_list_visibility = ?, message_list_visibility = ? WHERE account_id = ? AND id = ?`,
  ).run(labelList, messageList, accountId, labelId)
}

export function listLabelRows(db: DB, accountId: number): LabelRow[] {
  const rows = db
    .prepare(
      `SELECT id, name, type, color, label_list_visibility, message_list_visibility
       FROM labels WHERE account_id = ? ORDER BY type DESC, name`,
    )
    .all(accountId) as {
    id: string
    name: string
    type: string
    color: string | null
    label_list_visibility: string | null
    message_list_visibility: string | null
  }[]
  // Total (non-trash) and unread thread counts carrying this label.
  const countStmt = db.prepare(
    `SELECT
       COUNT(*) AS n,
       COALESCE(SUM(CASE WHEN threads.unread = 1 THEN 1 ELSE 0 END), 0) AS u
     FROM threads
     WHERE account_id = ?
       AND EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = ?)
       AND NOT EXISTS (SELECT 1 FROM json_each(threads.label_ids) WHERE json_each.value = 'TRASH')`,
  )
  return rows.map((r) => {
    const c = countStmt.get(accountId, r.id) as { n: number; u: number }
    return {
      id: r.id,
      name: r.name,
      type: r.type === 'system' ? 'system' : 'user',
      color: r.color,
      count: c.n,
      unreadCount: c.u,
      labelListVisibility: normList(r.label_list_visibility),
      messageListVisibility: normMsg(r.message_list_visibility),
    }
  })
}
```

- [ ] **Step 3e: Extend `LabelRow`** in `src/shared/types.ts` (lines 58-64):

```ts
export interface LabelRow {
  id: string
  name: string
  type: 'system' | 'user'
  color: string | null
  count: number
  unreadCount: number
  labelListVisibility: 'labelShow' | 'labelShowIfUnread' | 'labelHide'
  messageListVisibility: 'show' | 'hide'
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run tests/label-visibility-store.test.ts`
Expected: PASS (5 tests).

- [ ] **Step 5: Run the full suite** to catch `LabelRow` consumers that now need the new fields (test fixtures constructing a `LabelRow` literal will fail to type-check but tests run via esbuild — check for runtime breaks; fix any test/fixtures that build a bare `LabelRow`).

Run: `npm test`
Expected: PASS. If a test constructs a `LabelRow` object literal and TypeScript-only fields are missing, that's fine at runtime; only fix if a test asserts on the shape.

- [ ] **Step 6: Commit**

```bash
git add src/main/store/db.ts src/main/gmail/api-types.ts src/main/gmail/client.ts src/main/store/labels.ts src/shared/types.ts tests/label-visibility-store.test.ts
git commit -m "feat: wire label list/message-list visibility through the store"
```

---

### Task 1.2: `label:setVisibility` IPC + renderer API

**Files:**
- Modify: `src/main/ipc.ts` (add handler near `label:update`, ~line 541; ensure `setLabelVisibility` is imported from `./store/labels`)
- Modify: `src/renderer/src/api.ts` (add near `updateLabel`, line 108-110)

**Interfaces:**
- Consumes: `client.updateLabel(id, GmailLabelPatch)`, `setLabelVisibility(db, ...)`, `listLabelRows` (for the label's current name).
- Produces:
  - IPC `label:setVisibility(accountId, labelId, labelListVisibility, messageListVisibility)`
  - `api.updateLabelVisibility(accountId, labelId, labelListVisibility, messageListVisibility): Promise<void>`

- [ ] **Step 1: Add the IPC handler** in `src/main/ipc.ts`. First confirm/add the import — find the existing `import { listLabelRows } from './store/labels'` (used at line 583) and extend it to `import { listLabelRows, setLabelVisibility } from './store/labels'`. Then add after the `label:update` handler (after line 541):

```ts
  ipcMain.handle(
    'label:setVisibility',
    async (
      _e,
      accountId: number,
      labelId: string,
      labelListVisibility: 'labelShow' | 'labelShowIfUnread' | 'labelHide',
      messageListVisibility: 'show' | 'hide',
    ) => {
      const name = listLabelRows(ctx.db, accountId).find((l) => l.id === labelId)?.name
      await clientFor(ctx, accountId).updateLabel(labelId, {
        ...(name ? { name } : {}),
        labelListVisibility,
        messageListVisibility,
      })
      // Update the local row immediately, then broadcast so the sidebar
      // re-renders without waiting for a full label resync.
      setLabelVisibility(ctx.db, accountId, labelId, labelListVisibility, messageListVisibility)
      ctx.broadcast({ scope: 'labels', accountId })
    },
  )
```

- [ ] **Step 2: Add the renderer API** in `src/renderer/src/api.ts`, right after `updateLabel` (line 108-110):

```ts
  updateLabelVisibility: (
    accountId: number,
    labelId: string,
    labelListVisibility: 'labelShow' | 'labelShowIfUnread' | 'labelHide',
    messageListVisibility: 'show' | 'hide',
  ) => invoke<void>('label:setVisibility', accountId, labelId, labelListVisibility, messageListVisibility),
```

- [ ] **Step 3: Type-check**

Run: `npx tsc --noEmit -p tsconfig.json`
Expected: no new errors.

- [ ] **Step 4: Commit**

```bash
git add src/main/ipc.ts src/renderer/src/api.ts
git commit -m "feat: add label:setVisibility IPC and renderer API"
```

---

## Phase 2 — Icons

### Task 2.1: Add `Folder`, `Search`, `Tag` icons

**Files:**
- Modify: `src/renderer/src/components/icons.tsx`

**Interfaces:**
- Consumes: the existing `IconProps` type and the SVG wrapper convention already used by the other icon components in this file.
- Produces: `Folder`, `Search`, `Tag` icon components (same `IconProps` signature as siblings).

- [ ] **Step 1: Read one existing icon** (e.g. `Archive`) in `icons.tsx` to copy its exact `IconProps`/wrapper signature (size, stroke, className props). Then add three new exports following that exact pattern. Example bodies (adapt the wrapper to match siblings):

```tsx
export function Folder({ size = 18, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" className={className}>
      <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
    </svg>
  )
}

export function Search({ size = 18, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" className={className}>
      <circle cx="11" cy="11" r="8" />
      <line x1="21" y1="21" x2="16.65" y2="16.65" />
    </svg>
  )
}

export function Tag({ size = 18, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" className={className}>
      <path d="M20.59 13.41 13.41 20.59a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82Z" />
      <circle cx="7" cy="7" r="1" fill="currentColor" stroke="none" />
    </svg>
  )
}
```

> Note: if `IconProps` in this file also accepts a `style` prop or uses a different default size, match the actual definition — do not introduce a new prop shape.

- [ ] **Step 2: Type-check**

Run: `npx tsc --noEmit -p tsconfig.json`
Expected: no errors.

- [ ] **Step 3: Commit**

```bash
git add src/renderer/src/components/icons.tsx
git commit -m "feat: add Folder, Search and Tag icons"
```

---

## Phase 3 — Label context menu

### Task 3.1: `buildLabelMenu` pure builder

**Files:**
- Create: `src/renderer/src/lib/labelMenu.ts`
- Test: `tests/label-menu.test.ts`

**Interfaces:**
- Consumes: `MenuEntry` from `lib/contextMenu`; `LabelRow`, `AccountRow` from `shared/types`; `GMAIL_LABEL_COLORS` from `shared/labelColors`.
- Produces:
  - `interface LabelMenuActions { setColor; setListVisibility; setMessageVisibility; rename; addSublabel; remove; share }` (see code for exact signatures)
  - `interface LabelMenuStrings` (localized labels, injected so the builder stays pure/testable)
  - `buildLabelMenu(label: LabelRow, accounts: AccountRow[], currentAccountId: number, actions: LabelMenuActions, s: LabelMenuStrings): MenuEntry[]`

- [ ] **Step 1: Write the failing test**

```ts
// tests/label-menu.test.ts
import { describe, it, expect, vi } from 'vitest'
import { buildLabelMenu, type LabelMenuActions, type LabelMenuStrings } from '../src/renderer/src/lib/labelMenu'
import type { LabelRow, AccountRow } from '../src/renderer/src/../../shared/types'

const label: LabelRow = {
  id: 'L1', name: 'Work', type: 'user', color: null, count: 3, unreadCount: 1,
  labelListVisibility: 'labelShow', messageListVisibility: 'show',
}
const accounts: AccountRow[] = [
  { id: 1, email: 'me@x.nl', connectionState: 'connected', notificationsMuted: false, color: null, badgeEnabled: true, notifySound: 'chime' },
  { id: 2, email: 'other@x.nl', connectionState: 'connected', notificationsMuted: false, color: null, badgeEnabled: true, notifySound: 'chime' },
]
const strings: LabelMenuStrings = {
  color: 'Color', clearColor: 'none',
  inLabelList: 'In label list', show: 'Show', showIfUnread: 'Show if unread', hide: 'Hide',
  inMessageList: 'In message list',
  edit: 'Edit', remove: 'Delete label', addSublabel: 'Add sublabel', share: 'Share to account',
}
function actions(): LabelMenuActions {
  return { setColor: vi.fn(), setListVisibility: vi.fn(), setMessageVisibility: vi.fn(), rename: vi.fn(), addSublabel: vi.fn(), remove: vi.fn(), share: vi.fn() }
}
const ids = (m: ReturnType<typeof buildLabelMenu>) => m.map((i) => ('id' in i ? i.id : i.kind))

describe('buildLabelMenu', () => {
  it('includes color, both visibility groups, edit, delete, sublabel and share', () => {
    const m = buildLabelMenu(label, accounts, 1, actions(), strings)
    expect(ids(m)).toContain('color')
    expect(ids(m)).toContain('list.labelShow')
    expect(ids(m)).toContain('list.labelShowIfUnread')
    expect(ids(m)).toContain('list.labelHide')
    expect(ids(m)).toContain('msg.show')
    expect(ids(m)).toContain('msg.hide')
    expect(ids(m)).toContain('edit')
    expect(ids(m)).toContain('delete')
    expect(ids(m)).toContain('sublabel')
    expect(ids(m)).toContain('share')
  })

  it('marks the current list-visibility radio as checked', () => {
    const m = buildLabelMenu(label, accounts, 1, actions(), strings)
    const show = m.find((i) => 'id' in i && i.id === 'list.labelShow')
    expect(show && show.kind === 'check' && show.checked).toBe(true)
    const hide = m.find((i) => 'id' in i && i.id === 'list.labelHide')
    expect(hide && hide.kind === 'check' && hide.checked).toBe(false)
  })

  it('selecting a list-visibility radio calls setListVisibility with that value', () => {
    const a = actions()
    const m = buildLabelMenu(label, accounts, 1, a, strings)
    const hide = m.find((i) => 'id' in i && i.id === 'list.labelHide')
    if (hide && hide.kind === 'check') hide.onSelect()
    expect(a.setListVisibility).toHaveBeenCalledWith('labelHide')
  })

  it('share submenu lists only OTHER accounts and calls share with the target id', () => {
    const a = actions()
    const m = buildLabelMenu(label, accounts, 1, a, strings)
    const share = m.find((i) => 'id' in i && i.id === 'share')
    expect(share && share.kind === 'submenu').toBe(true)
    if (share && share.kind === 'submenu') {
      expect(share.items).toHaveLength(1)
      const target = share.items[0]
      if (target.kind === 'action') target.onSelect()
    }
    expect(a.share).toHaveBeenCalledWith(2)
  })

  it('omits the share item when there is only one account', () => {
    const m = buildLabelMenu(label, [accounts[0]], 1, actions(), strings)
    expect(ids(m)).not.toContain('share')
  })

  it('add-sublabel calls addSublabel with the parent name prefix', () => {
    const a = actions()
    const m = buildLabelMenu(label, accounts, 1, a, strings)
    const sub = m.find((i) => 'id' in i && i.id === 'sublabel')
    if (sub && sub.kind === 'action') sub.onSelect()
    expect(a.addSublabel).toHaveBeenCalledWith('Work')
  })
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/label-menu.test.ts`
Expected: FAIL — module not found.

- [ ] **Step 3: Write the builder**

```ts
// src/renderer/src/lib/labelMenu.ts
import type { MenuEntry } from './contextMenu'
import type { AccountRow, LabelRow } from '../../../shared/types'
import { GMAIL_LABEL_COLORS } from '../../../shared/labelColors'

export interface LabelMenuActions {
  setColor: (colorBg: string | null, colorText: string | null) => void
  setListVisibility: (v: 'labelShow' | 'labelShowIfUnread' | 'labelHide') => void
  setMessageVisibility: (v: 'show' | 'hide') => void
  rename: () => void
  addSublabel: (parentName: string) => void
  remove: () => void
  share: (targetAccountId: number) => void
}

export interface LabelMenuStrings {
  color: string
  clearColor: string
  inLabelList: string
  show: string
  showIfUnread: string
  hide: string
  inMessageList: string
  edit: string
  remove: string
  addSublabel: string
  share: string
}

export function buildLabelMenu(
  label: LabelRow,
  accounts: AccountRow[],
  currentAccountId: number,
  a: LabelMenuActions,
  s: LabelMenuStrings,
): MenuEntry[] {
  const others = accounts.filter((acc) => acc.id !== currentAccountId)

  const colorItems: MenuEntry[] = [
    { kind: 'action', id: 'color.none', label: s.clearColor, onSelect: () => a.setColor(null, null) },
    ...GMAIL_LABEL_COLORS.map((c) => ({
      kind: 'check' as const,
      id: `color.${c.bg}`,
      label: c.bg,
      checked: label.color === c.bg,
      onSelect: () => a.setColor(c.bg, c.text),
    })),
  ]

  const entries: MenuEntry[] = [
    { kind: 'submenu', id: 'color', label: s.color, items: colorItems },
    { kind: 'separator' },
    { kind: 'header', id: 'h.list', label: s.inLabelList },
    { kind: 'check', id: 'list.labelShow', label: s.show, checked: label.labelListVisibility === 'labelShow', onSelect: () => a.setListVisibility('labelShow') },
    { kind: 'check', id: 'list.labelShowIfUnread', label: s.showIfUnread, checked: label.labelListVisibility === 'labelShowIfUnread', onSelect: () => a.setListVisibility('labelShowIfUnread') },
    { kind: 'check', id: 'list.labelHide', label: s.hide, checked: label.labelListVisibility === 'labelHide', onSelect: () => a.setListVisibility('labelHide') },
    { kind: 'header', id: 'h.msg', label: s.inMessageList },
    { kind: 'check', id: 'msg.show', label: s.show, checked: label.messageListVisibility === 'show', onSelect: () => a.setMessageVisibility('show') },
    { kind: 'check', id: 'msg.hide', label: s.hide, checked: label.messageListVisibility === 'hide', onSelect: () => a.setMessageVisibility('hide') },
    { kind: 'separator' },
    { kind: 'action', id: 'edit', label: s.edit, onSelect: () => a.rename() },
    { kind: 'action', id: 'delete', label: s.remove, danger: true, onSelect: () => a.remove() },
    { kind: 'action', id: 'sublabel', label: s.addSublabel, onSelect: () => a.addSublabel(label.name) },
  ]

  if (others.length > 0) {
    entries.push({ kind: 'separator' })
    entries.push({
      kind: 'submenu',
      id: 'share',
      label: s.share,
      items: others.map((acc) => ({ kind: 'action' as const, id: `share.${acc.id}`, label: acc.email, onSelect: () => a.share(acc.id) })),
    })
  }

  return entries
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run tests/label-menu.test.ts`
Expected: PASS (6 tests).

- [ ] **Step 5: Commit**

```bash
git add src/renderer/src/lib/labelMenu.ts tests/label-menu.test.ts
git commit -m "feat: add buildLabelMenu context-menu builder"
```

---

### Task 3.2: Wire the label menu into `Sidebar` + `App`

**Files:**
- Modify: `src/renderer/src/components/Sidebar.tsx`
- Modify: `src/renderer/src/App.tsx`

**Interfaces:**
- Consumes: `useContextMenu`, `buildLabelMenu`, `LabelMenuActions`, `api.updateLabel`, `api.deleteLabel`, `api.createLabel`, `api.updateLabelVisibility`, `copyLabelToAccount`, `GMAIL_LABEL_COLORS`.
- Produces: `Sidebar` accepts a new `labelMenu?: { accounts: AccountRow[]; currentAccountId: number; actionsFor: (l: LabelRow) => LabelMenuActions }` prop and renders `useContextMenu().menu`; user-label rows get `onContextMenu`. `folderRow` unchanged.

- [ ] **Step 1: Add App-side label action helpers.** In `src/renderer/src/App.tsx`, near the existing label callbacks passed to `LabelManager` (find where `api.updateLabel`/`api.deleteLabel`/`api.createLabel` are called; there is an `onRename`/`onSetColor`/`onDelete`/`onCreate` wiring). Add a factory that builds `LabelMenuActions` for a given label, reusing `copyLabelToAccount` (lines 910-925) and `withAccount`:

```tsx
// App.tsx — add near the other label helpers
  const labelMenuActionsFor = (label: LabelRow): LabelMenuActions => ({
    setColor: (bg, text) =>
      withAccount((accountId) => api.updateLabel(accountId, label.id, label.name, bg ?? undefined, text ?? undefined)),
    setListVisibility: (v) =>
      withAccount((accountId) => api.updateLabelVisibility(accountId, label.id, v, label.messageListVisibility)),
    setMessageVisibility: (v) =>
      withAccount((accountId) => api.updateLabelVisibility(accountId, label.id, label.labelListVisibility, v)),
    rename: () => {
      const n = prompt(t('labels.renamePrompt'), label.name)
      if (n?.trim()) void withAccount((accountId) => api.updateLabel(accountId, label.id, n.trim()))
    },
    addSublabel: (parentName) => {
      const n = prompt(t('ctx.label.sublabelPrompt'), '')
      if (n?.trim()) void withAccount((accountId) => api.createLabel(accountId, `${parentName}/${n.trim()}`))
    },
    remove: () => {
      if (confirm(t('labels.deleteConfirm', { name: label.name })))
        void withAccount((accountId) => api.deleteLabel(accountId, label.id))
    },
    share: (targetAccountId) =>
      void copyLabelToAccount(targetAccountId, { accountId: selectedAccountId ?? -1, labelId: label.id, labelName: label.name }),
  })
```

> Verify `withAccount(fn)` runs `fn(selectedAccountId)` and is already defined (it is used by `forward`, App.tsx:934). Import `LabelMenuActions` and `LabelRow` at the top of App.tsx if not already imported.

- [ ] **Step 2: Pass the prop to `Sidebar`** where `<Sidebar ... />` is rendered in App.tsx (search for `onManageLabels={`). Add:

```tsx
        labelMenu={{
          accounts,
          currentAccountId: selectedAccountId ?? -1,
          actionsFor: labelMenuActionsFor,
        }}
```

- [ ] **Step 3: Consume it in `Sidebar.tsx`.** Add imports at the top:

```tsx
import type { AccountRow, LabelRow, ViewCounts } from '../../../shared/types'
import { useContextMenu } from './ContextMenu'
import { buildLabelMenu, type LabelMenuActions } from '../lib/labelMenu'
```

Add the prop to the `Sidebar` signature (after `onLabelDragChange?`):

```tsx
  labelMenu,
}: {
  // ...existing props...
  onLabelDragChange?: (dragging: boolean) => void
  labelMenu?: {
    accounts: AccountRow[]
    currentAccountId: number
    actionsFor: (l: LabelRow) => LabelMenuActions
  }
}) {
```

Inside the component body, near `const t = useT()`:

```tsx
  const ctx = useContextMenu()
  const labelStrings = {
    color: t('ctx.label.color'),
    clearColor: t('labels.none'),
    inLabelList: t('ctx.label.inLabelList'),
    show: t('ctx.label.show'),
    showIfUnread: t('ctx.label.showIfUnread'),
    hide: t('ctx.label.hide'),
    inMessageList: t('ctx.label.inMessageList'),
    edit: t('ctx.label.edit'),
    remove: t('ctx.label.delete'),
    addSublabel: t('ctx.label.addSublabel'),
    share: t('ctx.label.share'),
  }
```

- [ ] **Step 4: Add `onContextMenu` to the user-label row.** In `labelRow` (lines 187-208), on the outer `<div>`, add (only user labels reach `labelRow`, so no type guard needed):

```tsx
        onContextMenu={(e) => {
          if (labelMenu) ctx.open(e, buildLabelMenu(l, labelMenu.accounts, labelMenu.currentAccountId, labelMenu.actionsFor(l), labelStrings))
        }}
```

- [ ] **Step 5: Honor visibility in the sidebar's label list.** Change the `users` filter (line 110) to drop hidden labels and `labelShowIfUnread` labels with no unread:

```tsx
  const users = labels
    .filter((l) => l.type === 'user')
    .filter((l) => l.labelListVisibility !== 'labelHide')
    .filter((l) => l.labelListVisibility !== 'labelShowIfUnread' || l.unreadCount > 0)
    .sort((a, b) => a.name.localeCompare(b.name))
```

- [ ] **Step 6: Render the menu.** At the end of the returned JSX (before the closing `</div>` of the outer sidebar container, after `</nav>`), add:

```tsx
      {ctx.menu}
```

- [ ] **Step 7: Type-check + full suite**

Run: `npx tsc --noEmit -p tsconfig.json && npm test`
Expected: no type errors; all tests pass.

- [ ] **Step 8: Commit**

```bash
git add src/renderer/src/components/Sidebar.tsx src/renderer/src/App.tsx
git commit -m "feat: add right-click context menu to sidebar labels"
```

---

## Phase 4 — Message context menu

### Task 4.1: `buildThreadMenu` pure builder

**Files:**
- Create: `src/renderer/src/lib/threadMenu.ts`
- Test: `tests/thread-menu.test.ts`

**Interfaces:**
- Consumes (all concrete, verified to exist):
  - `MenuEntry` from `lib/contextMenu`; `ThreadRow`, `LabelRow` from `shared/types`.
  - `moveToTargets(thread, labels, t)` + `MoveTarget` from `src/renderer/src/lib/moveTo.ts`.
  - `snoozePresets(nowMs: number, t: TFunction): SnoozePreset[]` (`{ id, label, at }`) from `src/renderer/src/lib/snoozePresets.ts`.
  - `emailOf(addr): string` and `splitAddresses(s): string[]` from `src/shared/address.ts` (extract the primary sender email from `thread.participants`).
  - `TFunction` — reuse the type the two helpers above already import (from `../i18n`).
- Produces:
  - `interface ThreadMenuActions { reply; replyAll; forward; archive; trash; toggleRead; snooze; move; setLabels; mute; searchFromSender }`
  - `interface ThreadMenuStrings`
  - `buildThreadMenu(thread, labels, now, t, actions, strings): MenuEntry[]` — `t` is used ONLY to feed `moveToTargets`/`snoozePresets` (which localize folder/preset names); the menu's own row labels come from the injected `strings` so the builder stays testable with a `(k) => k` stub.

- [ ] **Step 1: Write the failing test**

```ts
// tests/thread-menu.test.ts
import { describe, it, expect, vi } from 'vitest'
import { buildThreadMenu, type ThreadMenuActions, type ThreadMenuStrings } from '../src/renderer/src/lib/threadMenu'
import type { ThreadRow, LabelRow } from '../src/renderer/src/../../shared/types'

const thread: ThreadRow = {
  id: 't1', snippet: '', subject: 'Hi', participants: 'easyJet <news@easyjet.com>',
  lastMessageAt: 0, unread: true, labelIds: ['INBOX'],
}
const labels: LabelRow[] = [
  { id: 'L1', name: 'Work', type: 'user', color: null, count: 0, unreadCount: 0, labelListVisibility: 'labelShow', messageListVisibility: 'show' },
]
const strings: ThreadMenuStrings = {
  reply: 'Reply', replyAll: 'Reply all', forward: 'Forward', archive: 'Archive', trash: 'Delete',
  markRead: 'Mark as read', markUnread: 'Mark as unread', snooze: 'Snooze', moveTo: 'Move to',
  labelAs: 'Label as', mute: 'Mute', searchFrom: 'Search emails from {sender}', noLabels: 'No labels',
}
function actions(): ThreadMenuActions {
  return {
    reply: vi.fn(), replyAll: vi.fn(), forward: vi.fn(), archive: vi.fn(), trash: vi.fn(),
    toggleRead: vi.fn(), snooze: vi.fn(), move: vi.fn(), setLabels: vi.fn(), mute: vi.fn(), searchFromSender: vi.fn(),
  }
}
const ids = (m: ReturnType<typeof buildThreadMenu>) => m.map((i) => ('id' in i ? i.id : i.kind))
const T = ((k: string) => k) as unknown as Parameters<typeof buildThreadMenu>[3] // TFunction stub

describe('buildThreadMenu', () => {
  it('lists the expected top-level items', () => {
    const m = buildThreadMenu(thread, labels, 0, T, actions(), strings)
    for (const id of ['reply', 'replyAll', 'forward', 'archive', 'trash', 'read', 'snooze', 'move', 'label', 'mute', 'search'])
      expect(ids(m)).toContain(id)
  })
  it('shows "Mark as read" when the thread is unread', () => {
    const m = buildThreadMenu(thread, labels, 0, T, actions(), strings)
    const read = m.find((i) => 'id' in i && i.id === 'read')
    expect(read && read.kind === 'action' && read.label).toBe('Mark as read')
  })
  it('shows "Mark as unread" when the thread is read', () => {
    const m = buildThreadMenu({ ...thread, unread: false }, labels, 0, T, actions(), strings)
    const read = m.find((i) => 'id' in i && i.id === 'read')
    expect(read && read.kind === 'action' && read.label).toBe('Mark as unread')
  })
  it('label submenu reflects applied labels and toggles via setLabels', () => {
    const a = actions()
    const m = buildThreadMenu({ ...thread, labelIds: ['INBOX', 'L1'] }, labels, 0, T, a, strings)
    const label = m.find((i) => 'id' in i && i.id === 'label')
    if (label && label.kind === 'submenu') {
      const chk = label.items[0]
      expect(chk.kind === 'check' && chk.checked).toBe(true)
      if (chk.kind === 'check') chk.onSelect()
    }
    expect(a.setLabels).toHaveBeenCalledWith([], ['L1']) // was applied -> remove
  })
  it('search-from-sender interpolates the sender and calls the action with a from: query', () => {
    const a = actions()
    const m = buildThreadMenu(thread, labels, 0, a, strings)
    const search = m.find((i) => 'id' in i && i.id === 'search')
    if (search && search.kind === 'action') {
      expect(search.label).toBe('Search emails from news@easyjet.com')
      search.onSelect()
    }
    expect(a.searchFromSender).toHaveBeenCalledWith('news@easyjet.com')
  })
})
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npx vitest run tests/thread-menu.test.ts`
Expected: FAIL — module not found.

- [ ] **Step 3: Write the builder.** First open `src/renderer/src/lib/sender.ts` to find the exact exported function that extracts the sender email from `participants` (ThreadList imports it). Use that; the test assumes it yields `news@easyjet.com` from `'easyJet <news@easyjet.com>'`. Also open the snooze-presets module (imported by `ThreadList.tsx`) for the exact export name and signature.

```ts
// src/renderer/src/lib/threadMenu.ts
import type { MenuEntry } from './contextMenu'
import type { LabelRow, ThreadRow } from '../../../shared/types'
import { moveToTargets, type MoveTarget } from './moveTo'
import { snoozePresets } from './snoozePresets'
import { emailOf, splitAddresses } from '../../../shared/address'
import type { TFunction } from '../i18n' // same type moveToTargets/snoozePresets already use

export interface ThreadMenuActions {
  reply: () => void
  replyAll: () => void
  forward: () => void
  archive: () => void
  trash: () => void
  toggleRead: () => void
  snooze: (at: number) => void
  move: (target: MoveTarget) => void
  setLabels: (add: string[], remove: string[]) => void
  mute: () => void
  searchFromSender: (email: string) => void
}

export interface ThreadMenuStrings {
  reply: string
  replyAll: string
  forward: string
  archive: string
  trash: string
  markRead: string
  markUnread: string
  snooze: string
  moveTo: string
  labelAs: string
  mute: string
  searchFrom: string // contains "{sender}"
  noLabels: string
}

export function buildThreadMenu(
  thread: ThreadRow,
  labels: LabelRow[],
  now: number,
  t: TFunction,
  a: ThreadMenuActions,
  s: ThreadMenuStrings,
): MenuEntry[] {
  const email = emailOf(splitAddresses(thread.participants)[0] ?? thread.participants)
  const users = labels.filter((l) => l.type === 'user')
  const moveTargets = moveToTargets(thread, labels, t)

  const labelItems: MenuEntry[] =
    users.length === 0
      ? [{ kind: 'action', id: 'nolabels', label: s.noLabels, disabled: true, onSelect: () => {} }]
      : users.map((l) => {
          const applied = thread.labelIds.includes(l.id)
          return {
            kind: 'check' as const,
            id: `label.${l.id}`,
            label: l.name,
            checked: applied,
            onSelect: () => a.setLabels(applied ? [] : [l.id], applied ? [l.id] : []),
          }
        })

  const snoozeItems: MenuEntry[] = snoozePresets(now, t).map((p) => ({
    kind: 'action' as const,
    id: `snooze.${p.id}`,
    label: p.label,
    onSelect: () => a.snooze(p.at),
  }))

  const moveItems: MenuEntry[] = moveTargets.map((tgt) => ({
    kind: 'action' as const,
    id: `move.${tgt.id}`,
    label: tgt.name,
    onSelect: () => a.move(tgt),
  }))

  return [
    { kind: 'action', id: 'reply', label: s.reply, onSelect: a.reply },
    { kind: 'action', id: 'replyAll', label: s.replyAll, onSelect: a.replyAll },
    { kind: 'action', id: 'forward', label: s.forward, onSelect: a.forward },
    { kind: 'separator' },
    { kind: 'action', id: 'archive', label: s.archive, onSelect: a.archive },
    { kind: 'action', id: 'trash', label: s.trash, danger: true, onSelect: a.trash },
    { kind: 'action', id: 'read', label: thread.unread ? s.markRead : s.markUnread, onSelect: a.toggleRead },
    { kind: 'submenu', id: 'snooze', label: s.snooze, items: snoozeItems },
    { kind: 'separator' },
    { kind: 'submenu', id: 'move', label: s.moveTo, items: moveItems },
    { kind: 'submenu', id: 'label', label: s.labelAs, items: labelItems },
    { kind: 'action', id: 'mute', label: s.mute, onSelect: a.mute },
    { kind: 'separator' },
    { kind: 'action', id: 'search', label: s.searchFrom.replace('{sender}', email), onSelect: () => a.searchFromSender(email) },
  ]
}
```

> Verified bindings (no adaptation needed): `moveToTargets`, `snoozePresets`, `emailOf`/`splitAddresses` all exist with the signatures above. `TFunction` is the type `snoozePresets`/`moveToTargets` already import — import it from the same place they do (`../i18n`). The builder takes the real `t` only to localize folder/preset names; its own rows use the injected `strings`, so the test passes a `(k) => k` stub for `t`. If `emailOf` returns the full address unchanged for a bare `news@easyjet.com`, the test expectation still holds.

- [ ] **Step 4: Run test to verify it passes**

Run: `npx vitest run tests/thread-menu.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/renderer/src/lib/threadMenu.ts tests/thread-menu.test.ts
git commit -m "feat: add buildThreadMenu context-menu builder"
```

---

### Task 4.2: App helpers for list-row reply/forward/search/move/label

**Files:**
- Modify: `src/renderer/src/App.tsx`

**Interfaces:**
- Consumes: `api.openThread`, `replyDraft`, `forwardSeed`, `openComposer`, `withAccount`, `searchSubmit`, `optimisticRemove`, `api.moveThread`, `api.setThreadLabels`, `moveToTargets`, `MoveTarget`.
- Produces (all take an explicit `threadId`/`thread`, so they work from any row):
  - `replyToThread(threadId, all)`, `forwardThread(threadId)`
  - `searchFromSender(email)`
  - `moveThreadTo(thread, target)` (threadId-parameterized variant of `moveOpenThreadTo`)
  - `setLabelsForThread(threadId, thread, add, remove)`

- [ ] **Step 1: Add the helpers** in `App.tsx`, next to `reply`/`forward` (lines 927-942):

```tsx
  // Reply/forward from any row: load the thread, act on its latest message.
  const replyToThread = (threadId: string, all: boolean) =>
    withAccount(async (accountId) => {
      const res = await api.openThread(accountId, threadId)
      const last = res.messages[res.messages.length - 1]
      if (!last) return
      const acct = accounts.find((a) => a.id === accountId)
      openComposer(replyDraft(last, res.thread, acct?.email ?? '', all))
    })

  const forwardThread = (threadId: string) =>
    withAccount(async (accountId) => {
      const res = await api.openThread(accountId, threadId)
      const last = res.messages[res.messages.length - 1]
      if (!last) return
      const attachments = await Promise.all(
        last.attachments.map(async (at) => ({
          filename: at.filename,
          mimeType: at.mimeType,
          contentBase64: await api.getAttachment(accountId, last.id, at.attachmentId),
        })),
      )
      openComposer({ ...forwardSeed(last), attachments })
    })

  const searchFromSender = (email: string) => searchSubmit(`from:${email}`)

  // threadId-parameterized variants of the reader-bound move/label helpers.
  const moveThreadTo = (thread: ThreadRow, target: MoveTarget) => {
    setToast(t('toast.movedTo', { name: target.name }))
    const call =
      target.kind === 'spam'
        ? (accountId: number) => api.reportSpam(accountId, thread.id)
        : (accountId: number) => {
            const removeLabel = view.kind === 'inbox' ? 'INBOX' : view.kind === 'label' ? view.labelId : null
            const removeReal = removeLabel && removeLabel !== 'ALL' && removeLabel !== 'ARCHIVE' ? removeLabel : null
            return api.moveThread(accountId, thread.id, target.id, removeReal)
          }
    optimisticRemove(thread.id, call, t('toast.moveFailed'))
  }

  const setLabelsForThread = (threadId: string, thread: ThreadRow, add: string[], remove: string[]) =>
    optimisticPatch(
      threadId,
      (r) => ({
        ...r,
        labelIds: [...r.labelIds.filter((id) => !remove.includes(id)), ...add].filter((id, i, arr) => arr.indexOf(id) === i),
      }),
      (accountId) => api.setThreadLabels(accountId, threadId, add, remove),
      t('toast.labelFailed'),
    )
```

> Confirm `MoveTarget` and `moveToTargets` are imported in App.tsx (MoveToMenu already uses them; check top imports and add if missing). `ThreadRow` is already imported.

- [ ] **Step 2: Type-check**

Run: `npx tsc --noEmit -p tsconfig.json`
Expected: no errors.

- [ ] **Step 3: Commit**

```bash
git add src/renderer/src/App.tsx
git commit -m "feat: add threadId-parameterized reply/forward/move/label helpers"
```

---

### Task 4.3: Wire the thread menu into `ThreadList` + `App`

**Files:**
- Modify: `src/renderer/src/components/ThreadList.tsx`
- Modify: `src/renderer/src/App.tsx`

**Interfaces:**
- Consumes: `useContextMenu`, `buildThreadMenu`, `ThreadMenuActions`, `moveToTargets`, and the App helpers from Task 4.2 plus existing `onArchive`/`onTrash`/`onToggleRead`/`onSnooze`.
- Produces: `ThreadList` accepts a new optional `contextActions?: { ... }` prop bundle and renders `useContextMenu().menu`; each row gets `onContextMenu`.

- [ ] **Step 1: Add the prop bundle to `ThreadList`.** Add imports:

```tsx
import { useContextMenu } from './ContextMenu'
import { buildThreadMenu } from '../lib/threadMenu'
import type { MoveTarget } from '../lib/moveTo' // for the contextActions prop type only
```

Add to the props type (near `removingIds?`):

```tsx
  contextActions?: {
    reply: (threadId: string) => void
    replyAll: (threadId: string) => void
    forward: (threadId: string) => void
    move: (thread: ThreadRow, target: MoveTarget) => void
    setLabels: (threadId: string, thread: ThreadRow, add: string[], remove: string[]) => void
    mute: (threadId: string) => void
    searchFromSender: (email: string) => void
  }
```

and to the destructure. Then inside the component:

```tsx
  const ctx = useContextMenu()
  const menuStrings = {
    reply: tr('reader.reply'), replyAll: tr('reader.replyAll'), forward: tr('reader.forward'),
    archive: tr('toolbar.archive'), trash: tr('toolbar.delete'),
    markRead: tr('ctx.mail.markRead'), markUnread: tr('ctx.mail.markUnread'),
    snooze: tr('threadList.snooze'), moveTo: tr('moveTo.title'), labelAs: tr('ctx.mail.labelAs'),
    mute: tr('ctx.mail.mute'), searchFrom: tr('ctx.mail.searchFrom'), noLabels: tr('reader.noLabels'),
  }
```

(`tr` is the local translate already used in ThreadList — confirm the variable name; the row uses `tr('threadList.dragToCopy')`.)

- [ ] **Step 2: Add `onContextMenu` to the row `<div>`** (ThreadList.tsx:153, alongside `onClick`):

```tsx
                onContextMenu={(e) => {
                  if (!onArchive || !onTrash || !onToggleRead || !onSnooze || !contextActions) return
                  ctx.open(
                    e,
                    buildThreadMenu(t, labels, Date.now(), tr, {
                      reply: () => contextActions.reply(t.id),
                      replyAll: () => contextActions.replyAll(t.id),
                      forward: () => contextActions.forward(t.id),
                      archive: () => onArchive(t.id),
                      trash: () => onTrash(t.id),
                      toggleRead: () => onToggleRead(t),
                      snooze: (at) => onSnooze(t, at),
                      move: (target) => contextActions.move(t, target),
                      setLabels: (add, remove) => contextActions.setLabels(t.id, t, add, remove),
                      mute: () => contextActions.mute(t.id),
                      searchFromSender: (email) => contextActions.searchFromSender(email),
                    }, menuStrings),
                  )
                }}
```

> Here the row's thread is bound to `t` and the local translate to `tr` (confirm those names in `ThreadList` — the row already calls `tr('threadList.dragToCopy')` and `snoozePresets(Date.now(), tr)`). The builder receives `tr` as its `t` param. The `moveToTargets` import added in Step 1 is only needed if you localize targets elsewhere; since the builder now computes them internally, you may drop that import from `ThreadList` — keep only `useContextMenu` and `buildThreadMenu`.

- [ ] **Step 3: Render the menu** — add `{ctx.menu}` just before the outermost closing tag of `ThreadList`'s returned JSX.

- [ ] **Step 4: Pass `contextActions` from App** at the `<ThreadList ... />` call site (App.tsx:1352-1398), after `onSnooze={snooze}`:

```tsx
      contextActions={{
        reply: (id) => void replyToThread(id, false),
        replyAll: (id) => void replyToThread(id, true),
        forward: (id) => void forwardThread(id),
        move: moveThreadTo,
        setLabels: setLabelsForThread,
        mute,
        searchFromSender,
      }}
```

> `mute` (App.tsx:766) already takes `threadId`. `moveThreadTo`, `setLabelsForThread`, `replyToThread`, `forwardThread`, `searchFromSender` come from Task 4.2.

- [ ] **Step 5: Type-check + full suite**

Run: `npx tsc --noEmit -p tsconfig.json && npm test`
Expected: no type errors; all tests pass.

- [ ] **Step 6: Commit**

```bash
git add src/renderer/src/components/ThreadList.tsx src/renderer/src/App.tsx
git commit -m "feat: add right-click context menu to thread rows"
```

---

## Phase 5 — Strings + verification

### Task 5.1: Add i18n strings (en + nl)

**Files:**
- Modify: `src/renderer/src/i18n/en.ts`
- Modify: `src/renderer/src/i18n/nl.ts`

**Interfaces:**
- Produces the `ctx.*` keys referenced by Sidebar and ThreadList. Reused existing keys (`labels.none`, `labels.renamePrompt`, `labels.deleteConfirm`, `reader.reply`, `reader.replyAll`, `reader.forward`, `reader.noLabels`, `toolbar.archive`, `toolbar.delete`, `threadList.snooze`, `moveTo.title`) are NOT re-added.

- [ ] **Step 1: Add to `en.ts`** (group with the other namespaces):

```ts
  'ctx.label.color': 'Label color',
  'ctx.label.inLabelList': 'In label list',
  'ctx.label.inMessageList': 'In message list',
  'ctx.label.show': 'Show',
  'ctx.label.showIfUnread': 'Show if unread',
  'ctx.label.hide': 'Hide',
  'ctx.label.edit': 'Edit',
  'ctx.label.delete': 'Delete label',
  'ctx.label.addSublabel': 'Add sublabel',
  'ctx.label.sublabelPrompt': 'New sublabel name',
  'ctx.label.share': 'Share to account',
  'ctx.mail.markRead': 'Mark as read',
  'ctx.mail.markUnread': 'Mark as unread',
  'ctx.mail.labelAs': 'Label as',
  'ctx.mail.mute': 'Mute',
  'ctx.mail.searchFrom': 'Search emails from {sender}',
```

- [ ] **Step 2: Add the same keys to `nl.ts`** with Dutch values:

```ts
  'ctx.label.color': 'Labelkleur',
  'ctx.label.inLabelList': 'In labellijst',
  'ctx.label.inMessageList': 'In berichtenlijst',
  'ctx.label.show': 'Tonen',
  'ctx.label.showIfUnread': 'Tonen wanneer ongelezen',
  'ctx.label.hide': 'Verbergen',
  'ctx.label.edit': 'Bewerken',
  'ctx.label.delete': 'Label verwijderen',
  'ctx.label.addSublabel': 'Sublabel toevoegen',
  'ctx.label.sublabelPrompt': 'Naam van nieuw sublabel',
  'ctx.label.share': 'Delen met account',
  'ctx.mail.markRead': 'Markeren als gelezen',
  'ctx.mail.markUnread': 'Markeren als ongelezen',
  'ctx.mail.labelAs': 'Labelen als',
  'ctx.mail.mute': 'Negeren',
  'ctx.mail.searchFrom': 'Zoek e-mails van {sender}',
```

- [ ] **Step 3: Verify no missing keys.** Run the app dev build or grep to confirm every `t('ctx.…')` used has a matching key in both files (the i18n falls back with a dev warning otherwise).

Run: `grep -rho "ctx\.[a-zA-Z.]*" src/renderer/src | sort -u` and cross-check against both files.

- [ ] **Step 4: Commit**

```bash
git add src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts
git commit -m "feat: add context-menu i18n strings (en, nl)"
```

---

### Task 5.2: Full verification + manual smoke

- [ ] **Step 1: Type-check + full test suite**

Run: `npx tsc --noEmit -p tsconfig.json && npm test`
Expected: no type errors; all tests pass (including the 5 new test files).

- [ ] **Step 2: Build the renderer** to catch bundler/Tailwind issues.

Run: `npm run build` (or the project's build script — check `package.json`)
Expected: build succeeds.

- [ ] **Step 3: Manual smoke (per the run/verify skills).** Launch the app and verify:
  - Right-click a user label in the sidebar → menu shows color submenu, both visibility groups (radios reflect state), Edit, Delete, Add sublabel, and "Share to account" (only when ≥2 accounts). Set a color; toggle "Hide" and confirm the label disappears from the sidebar; toggle "Show if unread" and confirm it only shows when it has unread mail. Add a sublabel; rename; delete.
  - "Share to account" → pick another account → confirm the copy toast fires and the transfer strip shows progress (same as the drag path).
  - Right-click a thread row → menu shows Reply/Reply all/Forward, Archive, Delete, Mark as (un)read, Snooze (presets), Move to (submenu), Label as (submenu, checkmarks reflect applied labels), Mute, and "Search emails from <sender>". Exercise each: reply/forward open the composer; archive/trash/mute remove the row; snooze works; move + label work; search switches to a `from:` search.
  - Menu flips at the right/bottom screen edges; Escape and outside-click close it and do NOT also close an open thread.

- [ ] **Step 4:** If anything fails, debug with `superpowers:systematic-debugging`, fix, re-run Steps 1-2, and commit the fix.

---

## Self-Review (completed by plan author)

- **Spec coverage:** ContextMenu primitive (Task 0.1-0.2) ✓; label color (3.1/3.2) ✓; label list & message-list visibility incl. backend (1.1/1.2, 3.2) ✓; edit/delete/sublabel (3.1/3.2) ✓; share-to-account no drag (3.1/3.2 reusing copy backend) ✓; message menu existing actions (4.1/4.3) ✓; reply/forward from list (4.2) ✓; search-from-sender (4.1/4.2/4.3) ✓; `labelShowIfUnread` unread-count caveat resolved locally via `threads.unread` (1.1) ✓; i18n en+nl (5.1) ✓; excluded items (Tasks add nothing for Tasks/tab/attachment/new-window) ✓.
- **Placeholders:** none — every code step has real code bound to verified existing exports (`moveToTargets`, `snoozePresets`, `emailOf`/`splitAddresses`, `TFunction`, all icon names, all reused i18n keys). One remaining implementer judgement call: matching the exact `IconProps` shape in `icons.tsx` (Task 2.1 flags it) — verified to exist, shape copied from a sibling at implementation time.
- **Type consistency:** `MenuItem`/`MenuEntry`, `LabelRow` new fields, `LabelMenuActions`/`ThreadMenuActions`, and the `ctx.*` keys are used consistently across tasks. `updateLabelVisibility` signature matches the IPC handler. `buildThreadMenu(thread, labels, now, t, actions, strings)` is called identically in Task 4.3 and the Task 4.1 test (`t` stubbed).
