# Shortcut Schemes Wave 3 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement Wave 3 of the approved shortcut-schemes spec (`docs/superpowers/specs/2026-07-14-shortcut-schemes-design.md`) — the "new actions to build" table. Each row lands as real API/IPC/UI work plus a binding: report spam (`!`), mute (`m`), important / not important (`+`/`=` and `-`), delete forever (Shift+Delete with a confirm dialog), move-to menu (`v` / Ctrl+Shift+V), print (Ctrl+P), and sync now (F9). Waves 1–2 are prerequisites, not scope.

**Architecture:** Every mail-mutating action rides the existing server-first pipeline: a sugar function in `src/main/sync/actions.ts` over `setThreadLabelsAction` (spam = `+SPAM −INBOX`, mute = `+MUTE −INBOX`, important = `±IMPORTANT`), a `thread:*` handler in `src/main/ipc.ts` shaped exactly like `thread:setStarred`, a wrapper in `src/renderer/src/api.ts`, and an App.tsx handler with a localized toast. No new `GmailClient` method is needed — everything Gmail-facing goes through `modifyThread`/`trashThread`. Delete-forever is **deliberately routed to a confirmed trash** (scope conclusion in Task 2: `gmail.modify` cannot call `threads.delete`). The move-to menu is a modal overlay (ShortcutCheatSheet/LabelsMenu patterns) fed by pure, node-testable helpers in `lib/moveTo.ts`. Print builds a self-contained HTML document in a pure `lib/printDocument.ts` helper and prints it via a hidden main-process BrowserWindow. Sync-now exposes the sync loop's existing tick through `AppContext.syncNow` and a `sync:now` IPC channel. Task 6 wires all eight new `ShortcutAction` members into both scheme tables — including the review-mandated `shift: false` pin on the plain-Delete binding — and the cheat sheet picks the rows up for free.

**Tech Stack:** Electron + React + TypeScript; vitest (node environment, pure-function tests only — no DOM/jsdom); better-sqlite3 store; i18n via `src/renderer/src/i18n` (`en.ts` + `nl.ts`, nl key-parity type-enforced).

## Global Constraints

- TDD strictly: every behavior with a pure surface lands as a failing test first, then the minimal implementation. Tasks whose only surface is React/Electron glue (Task 2's confirm dialog, IPC handler bodies, the overlay component's JSX) are verified by typecheck + full suite, per the Wave-1 Task 5 precedent.
- Commit style is type-only Conventional Commits, imperative, <72 chars, NO Co-authored-by trailer (e.g. `feat: add spam, mute and important thread actions`).
- All user-facing strings via i18n en+nl per `.claude/skills/localizing-ui-strings/SKILL.md` (informal-"je" Dutch, Gmail's own Dutch terminology — mute is "negeren", keys in BOTH `en.ts` and `nl.ts`, same section position). Confirm dialogs, toasts, and menu strings included — a `confirm()` message is user-facing text.
- vitest node env (pure tests only) — never test React components; test the pure helpers and store actions they consume. Store-touching tests use in-memory better-sqlite3 exactly like `tests/actions.test.ts` / `tests/labels-store.test.ts` (`openDb(':memory:')` + `upsertAccount` + `upsertThread`, fake `ThreadActor`).
- `npm run typecheck` and `npm test` must pass at every commit.
- **This wave executes AFTER Wave 2 on the same stacked branch.** Anchors quoted below are Wave-1 code (the reviewed engine in `lib/shortcuts.ts`, App.tsx's dispatch switch, `ShortcutUiState` with its six Wave-1 fields). Where Wave 2 extended an anchor (extra union members, extra `shortcutCtxRef` entries, extra `ShortcutUiState` fields), apply the same edit at the moved anchor and extend test fixtures with the new fields' neutral values — typecheck points at every such spot.
- Never weaken the engine's policies: suppression semantics, the gmail no-chords rule, the never-claim list (Ctrl+W, Ctrl/Cmd+Q off Windows), and **alt chords are never claimed** stay untouched.

## Scope conclusions (decided up front, referenced by tasks)

1. **Delete forever cannot be real under this app's OAuth scope.** The app requests `gmail.modify` (+`gmail.settings.basic`, `directory.readonly`) — `src/main/auth/oauth.ts` `GMAIL_SCOPES`. Google's scope definition for `gmail.modify` is "all read/write operations **except immediate, permanent deletion of threads and messages, bypassing Trash**", and the API reference lists only `https://mail.google.com/` as a valid scope for `users.threads.delete` / `users.messages.delete`. Calling `threads.delete` with our token 403s, always. Adding the full-mail scope is rejected: it is a restricted scope (heavier Google verification) bought for one chord. **Decision:** Shift+Delete = localized confirm dialog stating the limitation, then the existing `thread:trash` (Gmail purges Trash after 30 days). No `threads.delete` client method, no dead code path.
2. **The Outlook "report spam" chord Ctrl+Alt+J is descoped.** The Wave-1 engine never claims alt chords (spec: "alt chords are never claimed"; `chordMatches` rejects `altKey`, and `KeyChord` has no `alt` field), and classic Outlook's Ctrl+Alt+J is semantically "mark as **not** junk" anyway — binding it to *report* spam would invert muscle memory. Report spam ships as Gmail-scheme `!` only.
3. Per the spec table's Outlook "—" cells, mute and important are Gmail-scheme only; per its Gmail "—" cells, delete-forever, print, and sync-now are Outlook-scheme only.

---

### Task 1: Spam, mute, and important — action sugar + IPC family + renderer handlers

Three sugar functions over `setThreadLabelsAction` in `src/main/sync/actions.ts` (mirroring `setThreadStarred` exactly), three IPC handlers shaped like `thread:setStarred`, three `api.ts` wrappers, and App.tsx handlers with toasts. Gmail semantics encoded: report spam and mute both leave the inbox (that is Gmail's own behavior, spam and mute archive); `MUTE` is a real hidden Gmail label id — it never appears in `labels.list`, but `threads.modify` accepts it and Gmail then keeps future replies of the thread out of the inbox server-side. `+`/`-` set an absolute IMPORTANT state (no toggle, no read-before-write).

**Files:**

- Modify: `src/main/sync/actions.ts`
- Modify: `src/main/ipc.ts`
- Modify: `src/renderer/src/api.ts`
- Modify: `src/renderer/src/App.tsx`
- Modify: `src/renderer/src/lib/shortcuts.ts` (four `ShortcutAction` union members only — bindings land in Task 6)
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts`
- Test: `tests/actions.test.ts` (extend)

**Interfaces:**

- Consumes (existing, unchanged):
  - `setThreadLabelsAction(db, accountId, threadId, add: string[], remove: string[], client: ThreadActor, notify): Promise<void>` and `type ThreadActor` from `src/main/sync/actions.ts`
  - `clientFor(ctx, accountId)`, `ctx.broadcast({ scope: 'threads', accountId })` — the `thread:setStarred` handler shape in `src/main/ipc.ts` (~line 383)
  - In App.tsx: `withAccount`, `setOpenedThread`, `setToast`, `t`, the `shortcutCtxRef` object and the `switch (result.action)` dispatch
- Produces:
  - `export function reportSpamThread(db: DB, accountId: number, threadId: string, client: ThreadActor, notify: () => void): Promise<void>`
  - `export function muteThreadAction(db: DB, accountId: number, threadId: string, client: ThreadActor, notify: () => void): Promise<void>`
  - `export function setThreadImportant(db: DB, accountId: number, threadId: string, important: boolean, client: ThreadActor, notify: () => void): Promise<void>`
  - IPC channels `thread:reportSpam`, `thread:mute`, `thread:setImportant`; `api.reportSpam`, `api.muteThread`, `api.setThreadImportant`
  - `ShortcutAction` gains `'reportSpam' | 'mute' | 'markImportant' | 'markNotImportant'`
  - App handlers `reportSpam(threadId)`, `mute(threadId)`, `setImportant(threadId, important)` + four dispatch cases
  - i18n keys `toast.spam`, `toast.muted`, `toast.important`, `toast.notImportant`

**Steps:**

- [ ] Extend `tests/actions.test.ts` (failing first). Add the three imports to the existing `../src/main/sync/actions` import list (`reportSpamThread`, `muteThreadAction`, `setThreadImportant`) and append:

```ts
// --- wave-3 shortcut actions: spam / mute / important (sugar over setThreadLabelsAction) ---

test('reportSpamThread adds SPAM and removes INBOX, server-first', async () => {
  const { db, accountId, actor, calls } = setup()
  await reportSpamThread(db, accountId, 't1', actor, () => {})
  expect(calls).toEqual(['modify t1 +SPAM -INBOX'])
  const row = getThread(db, accountId, 't1')!
  expect(row.labelIds).toContain('SPAM')
  expect(row.labelIds).not.toContain('INBOX')
  expect(listThreads(db, accountId)).toHaveLength(0) // gone from the inbox list
})

test('muteThreadAction adds the hidden MUTE label and archives', async () => {
  const { db, accountId, actor, calls } = setup()
  await muteThreadAction(db, accountId, 't1', actor, () => {})
  expect(calls).toEqual(['modify t1 +MUTE -INBOX'])
  const row = getThread(db, accountId, 't1')!
  expect(row.labelIds).toContain('MUTE')
  expect(row.labelIds).not.toContain('INBOX')
})

test('setThreadImportant sets an absolute IMPORTANT state, both ways', async () => {
  const { db, accountId, actor, calls } = setup()
  await setThreadImportant(db, accountId, 't1', true, actor, () => {})
  expect(calls).toEqual(['modify t1 +IMPORTANT -'])
  expect(getThread(db, accountId, 't1')!.labelIds).toContain('IMPORTANT')
  await setThreadImportant(db, accountId, 't1', false, actor, () => {})
  expect(calls[1]).toBe('modify t1 + -IMPORTANT')
  expect(getThread(db, accountId, 't1')!.labelIds).not.toContain('IMPORTANT')
})

test('a failing API call leaves spam/mute/important untouched locally', async () => {
  const { db, accountId } = setup()
  const failing: ThreadActor = {
    modifyThread: async () => {
      throw new Error('boom')
    },
    trashThread: async () => {},
  }
  await expect(reportSpamThread(db, accountId, 't1', failing, () => {})).rejects.toThrow('boom')
  await expect(muteThreadAction(db, accountId, 't1', failing, () => {})).rejects.toThrow('boom')
  await expect(setThreadImportant(db, accountId, 't1', true, failing, () => {})).rejects.toThrow('boom')
  expect(getThread(db, accountId, 't1')!.labelIds).toEqual(['INBOX', 'UNREAD'])
})
```

- [ ] Run it and confirm the expected failure:

```bash
npx vitest run tests/actions.test.ts
```

Expected: `SyntaxError: The requested module '.../src/main/sync/actions' does not provide an export named 'muteThreadAction'`.

- [ ] Implement in `src/main/sync/actions.ts`, appended after `setThreadStarred`:

```ts
// --- wave-3 shortcut actions (spec: shortcut-schemes Wave 3) ---------------
// All three are sugar over setThreadLabelsAction, mirroring setThreadStarred:
// server-first modify, then the same local label update. Spam and mute also
// remove INBOX — that is Gmail's own semantic (reporting spam and muting both
// archive the conversation), not app policy.

export function reportSpamThread(
  db: DB,
  accountId: number,
  threadId: string,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  return setThreadLabelsAction(db, accountId, threadId, ['SPAM'], ['INBOX'], client, notify)
}

// MUTE is a real but hidden Gmail label id: it never appears in labels.list,
// yet threads.modify accepts it, and Gmail then keeps future replies of the
// muted thread out of the inbox server-side. The id lingering in our local
// labelIds is harmless — no view filters on it.
export function muteThreadAction(
  db: DB,
  accountId: number,
  threadId: string,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  return setThreadLabelsAction(db, accountId, threadId, ['MUTE'], ['INBOX'], client, notify)
}

export function setThreadImportant(
  db: DB,
  accountId: number,
  threadId: string,
  important: boolean,
  client: ThreadActor,
  notify: () => void,
): Promise<void> {
  return setThreadLabelsAction(
    db,
    accountId,
    threadId,
    important ? ['IMPORTANT'] : [],
    important ? [] : ['IMPORTANT'],
    client,
    notify,
  )
}
```

- [ ] Run the actions suite; green:

```bash
npx vitest run tests/actions.test.ts
```

- [ ] Add the IPC handlers in `src/main/ipc.ts`. Extend the existing `./sync/actions` import with `muteThreadAction, reportSpamThread, setThreadImportant`, then insert directly after the `thread:setStarred` handler:

```ts
  // Wave-3 shortcut actions: same shape as thread:setStarred (server-first
  // label sugar + threads broadcast).
  ipcMain.handle('thread:reportSpam', (_e, accountId: number, threadId: string) =>
    reportSpamThread(ctx.db, accountId, threadId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    ),
  )
  ipcMain.handle('thread:mute', (_e, accountId: number, threadId: string) =>
    muteThreadAction(ctx.db, accountId, threadId, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    ),
  )
  ipcMain.handle('thread:setImportant', (_e, accountId: number, threadId: string, important: boolean) =>
    setThreadImportant(ctx.db, accountId, threadId, important, clientFor(ctx, accountId), () =>
      ctx.broadcast({ scope: 'threads', accountId }),
    ),
  )
```

- [ ] Add the wrappers in `src/renderer/src/api.ts`, directly after `setThreadStarred`:

```ts
  reportSpam: (accountId: number, threadId: string) => invoke<void>('thread:reportSpam', accountId, threadId),
  muteThread: (accountId: number, threadId: string) => invoke<void>('thread:mute', accountId, threadId),
  setThreadImportant: (accountId: number, threadId: string, important: boolean) =>
    invoke<void>('thread:setImportant', accountId, threadId, important),
```

- [ ] Extend the `ShortcutAction` union in `src/renderer/src/lib/shortcuts.ts` with four new final members (after `'openCheatSheet'` and any Wave-2 members):

```ts
  | 'reportSpam'
  | 'mute'
  | 'markImportant'
  | 'markNotImportant'
```

- [ ] Add the i18n keys. In `src/renderer/src/i18n/en.ts`, insert a new section directly after the `// --- transfer / copy toasts ---` block:

```ts
  // --- thread action toasts + confirms (shortcut wave 3) ---
  'toast.spam': 'Conversation marked as spam',
  'toast.muted': 'Conversation muted',
  'toast.important': 'Marked as important',
  'toast.notImportant': 'Marked as not important',
```

In `src/renderer/src/i18n/nl.ts`, same position (directly after its `// --- transfer / copy toasts ---` block):

```ts
  // --- thread action toasts + confirms (shortcut wave 3) ---
  'toast.spam': 'Gesprek gemarkeerd als spam',
  'toast.muted': 'Gesprek genegeerd',
  'toast.important': 'Gemarkeerd als belangrijk',
  'toast.notImportant': 'Gemarkeerd als niet belangrijk',
```

("Negeren" is Gmail's own Dutch term for mute.)

- [ ] Wire App.tsx. Three edits:

  1. Add the handlers directly after the `const trash = ...` block:

```ts
  const reportSpam = (threadId: string) =>
    withAccount(async (accountId) => {
      await api.reportSpam(accountId, threadId)
      setOpenedThread((cur) => (cur?.thread.id === threadId ? null : cur))
      setToast(t('toast.spam'))
    })

  const mute = (threadId: string) =>
    withAccount(async (accountId) => {
      await api.muteThread(accountId, threadId)
      setOpenedThread((cur) => (cur?.thread.id === threadId ? null : cur))
      setToast(t('toast.muted'))
    })

  // '+' / '-' set an absolute state (Gmail semantics), not a toggle — no need
  // to read the thread's current IMPORTANT membership first. Nothing in the
  // reader displays IMPORTANT, so no local openedThread patch is needed; the
  // store broadcast keeps the lists honest.
  const setImportant = (threadId: string, important: boolean) =>
    withAccount(async (accountId) => {
      await api.setThreadImportant(accountId, threadId, important)
      setToast(important ? t('toast.important') : t('toast.notImportant'))
    })
```

  2. Add `reportSpam,`, `mute,`, `setImportant,` to the `shortcutCtxRef` object — BOTH the `useRef({ ... })` initializer and the `shortcutCtxRef.current = { ... }` assignment.

  3. Add four dispatch cases in the `switch (result.action)` block, after the `case 'toggleStar':` case:

```ts
        case 'reportSpam':
          if (ctx.openedThread) ctx.reportSpam(ctx.openedThread.thread.id)
          break
        case 'mute':
          if (ctx.openedThread) ctx.mute(ctx.openedThread.thread.id)
          break
        case 'markImportant':
          if (ctx.openedThread) ctx.setImportant(ctx.openedThread.thread.id, true)
          break
        case 'markNotImportant':
          if (ctx.openedThread) ctx.setImportant(ctx.openedThread.thread.id, false)
          break
```

- [ ] Run everything; all green:

```bash
npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/main/sync/actions.ts src/main/ipc.ts src/renderer/src/api.ts src/renderer/src/App.tsx src/renderer/src/lib/shortcuts.ts src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/actions.test.ts
git commit -m "feat: add spam, mute and important thread actions"
```

---

### Task 2: Delete forever (Shift+Delete) — scope conclusion applied + confirmed trash

Apply scope conclusion #1: no `threads.delete`, no scope escalation. The `'deleteForever'` action shows a localized `confirm()` (the house dialog pattern — `LabelManager.tsx:86`, `AccountsTab.tsx:77`, `FiltersPanel.tsx:127`) whose text states the limitation honestly, then reuses the existing `trash()` App handler (`thread:trash` IPC → `trashThreadAction`, which already closes the reader via `setOpenedThread`). A thread already in the Trash is a silent no-op — there is nothing left to move. No main-process change at all. This task has no pure-function surface (a `confirm()` call is DOM), so verification is typecheck + full suite (Wave-1 Task 5 precedent); the routing behavior gets its tests in Task 6.

**Files:**

- Modify: `src/renderer/src/App.tsx`
- Modify: `src/renderer/src/lib/shortcuts.ts` (one union member)
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts`

**Interfaces:**

- Consumes: App's existing `trash(threadId)` handler; `ThreadRow` (`labelIds: string[]`) from `src/shared/types.ts`; `confirm()`/`t` house pattern.
- Produces: `ShortcutAction` gains `'deleteForever'`; App handler `deleteForever(thread: ThreadRow)` + dispatch case; i18n key `confirm.deleteForever`.

**Steps:**

- [ ] Extend the `ShortcutAction` union in `src/renderer/src/lib/shortcuts.ts` with a new final member:

```ts
  | 'deleteForever'
```

- [ ] Add the i18n key to the wave-3 section created in Task 1. `en.ts`:

```ts
  'confirm.deleteForever': "Gmail doesn't allow this app to delete mail permanently. The conversation will be moved to the Trash instead; Gmail deletes it there forever after 30 days. Continue?",
```

`nl.ts`, same position:

```ts
  'confirm.deleteForever': 'Gmail staat deze app niet toe om e-mail definitief te verwijderen. Het gesprek wordt in plaats daarvan naar de prullenbak verplaatst; Gmail verwijdert het daar na 30 dagen definitief. Doorgaan?',
```

- [ ] Add the App handler directly after the `setImportant` handler from Task 1:

```ts
  // Shift+Delete (outlook scheme). True skip-Trash deletion needs the full
  // https://mail.google.com/ OAuth scope — this app's gmail.modify scope
  // (src/main/auth/oauth.ts) cannot call threads.delete, by Google's own
  // scope definition. Deliberate decision (wave-3 plan, scope conclusion #1):
  // keep the narrow scope and route the chord to a confirmed trash; the
  // confirm text tells the user exactly that. Already-trashed threads are a
  // silent no-op — there is nothing left to move.
  const deleteForever = (thread: ThreadRow) => {
    if (thread.labelIds.includes('TRASH')) return
    if (!confirm(t('confirm.deleteForever'))) return
    trash(thread.id)
  }
```

- [ ] Add `deleteForever,` to the `shortcutCtxRef` initializer AND assignment, then add the dispatch case after `case 'markNotImportant':`'s `break`:

```ts
        case 'deleteForever':
          if (ctx.openedThread) ctx.deleteForever(ctx.openedThread.thread)
          break
```

- [ ] Run everything; all green:

```bash
npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/App.tsx src/renderer/src/lib/shortcuts.ts src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts
git commit -m "feat: confirm and trash on the delete-forever shortcut"
```

---

### Task 3: Move-to menu (`v` / Ctrl+Shift+V)

A modal "Move to" overlay: pure target-list/filter/arrow-step helpers in a new `src/renderer/src/lib/moveTo.ts` (node-tested), a `MoveToMenu` component following the ShortcutCheatSheet modal + LabelsMenu capture-phase-Escape patterns, and App wiring. Destinations mirror Gmail's Move-to: Inbox (when the thread left it), every user label the thread doesn't already carry, Spam, Trash — executed via the existing `api.moveThread` (which routes `TRASH` to a real trash) with the same source-label derivation as `dropOnLabel`, except Spam which goes through Task 1's `api.reportSpam`. While the menu is open the App router is doubly inert: the filter input keeps focus (`inInput`) and `uiState.overlayOpen` includes the menu.

**Files:**

- Create: `src/renderer/src/lib/moveTo.ts`
- Create: `src/renderer/src/components/MoveToMenu.tsx`
- Modify: `src/renderer/src/App.tsx`
- Modify: `src/renderer/src/lib/shortcuts.ts` (one union member)
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts`
- Test: Create `tests/move-to.test.ts`

**Interfaces:**

- Consumes:
  - `type ThreadRow`, `type LabelRow` from `src/shared/types.ts`; `type TFunction` from `src/renderer/src/i18n` (type-only import — keeps the lib node-testable)
  - Existing i18n keys `folder.inbox`, `folder.spam`, `folder.trash`
  - `api.moveThread(accountId, threadId, target, removeLabel)` and Task 1's `api.reportSpam`
  - App's `dropOnLabel` remove-label derivation (`view.kind === 'inbox' ? 'INBOX' : view.kind === 'label' ? view.labelId : null`, never `'ALL'`/`'ARCHIVE'`)
  - Wave-1's `uiState.overlayOpen` expression in App.tsx (`overlayOpen: ctx.cheatSheetOpen` — possibly extended by Wave 2)
- Produces (from `src/renderer/src/lib/moveTo.ts`):
  - `export type MoveTargetKind = 'inbox' | 'label' | 'spam' | 'trash'`
  - `export interface MoveTarget { id: string; name: string; kind: MoveTargetKind }`
  - `export function moveToTargets(thread: ThreadRow, labels: LabelRow[], t: TFunction): MoveTarget[]`
  - `export function filterTargets(targets: MoveTarget[], query: string): MoveTarget[]`
  - `export function stepActiveIndex(count: number, current: number, delta: 1 | -1): number`
  - `export function MoveToMenu(props: { thread: ThreadRow; labels: LabelRow[]; onMove: (target: MoveTarget) => void; onClose: () => void }): JSX.Element` in the component file
  - `ShortcutAction` gains `'moveTo'`; App state `moveToOpen` + handler `moveOpenThreadTo(threadId, target)`; i18n keys `moveTo.title`, `moveTo.filterPlaceholder`, `moveTo.empty`, `toast.movedTo`

**Steps:**

- [ ] Write the failing test `tests/move-to.test.ts`:

```ts
import { expect, test } from 'vitest'
import { t } from '../src/renderer/src/i18n'
import { filterTargets, moveToTargets, stepActiveIndex, type MoveTarget } from '../src/renderer/src/lib/moveTo'
import type { LabelRow, ThreadRow } from '../src/shared/types'

function label(id: string, name: string, type: 'user' | 'system'): LabelRow {
  return { id, name, type, color: null, count: 0 }
}
const labels: LabelRow[] = [
  label('Label_1', 'Receipts', 'user'),
  label('Label_2', 'Travel', 'user'),
  label('STARRED', 'Starred', 'system'),
]
function thread(labelIds: string[]): ThreadRow {
  return { id: 't1', snippet: '', subject: 's', participants: '', lastMessageAt: 1, unread: false, labelIds }
}

test('an inbox thread is offered user labels, spam and trash — not the inbox itself', () => {
  const targets = moveToTargets(thread(['INBOX']), labels, t)
  expect(targets.map((tg) => tg.id)).toEqual(['Label_1', 'Label_2', 'SPAM', 'TRASH'])
  expect(targets.map((tg) => tg.kind)).toEqual(['label', 'label', 'spam', 'trash'])
})

test('an archived thread is offered the inbox first, with its localized name', () => {
  const targets = moveToTargets(thread([]), labels, t)
  expect(targets[0]).toEqual({ id: 'INBOX', name: t('folder.inbox'), kind: 'inbox' })
})

test('labels the thread already carries and system labels are never offered', () => {
  const ids = moveToTargets(thread(['INBOX', 'Label_1']), labels, t).map((tg) => tg.id)
  expect(ids).not.toContain('Label_1')
  expect(ids).not.toContain('STARRED')
  expect(ids).toContain('Label_2')
})

test('spam and trash use localized names and drop off when already applied', () => {
  const targets = moveToTargets(thread(['INBOX']), labels, t)
  expect(targets.find((tg) => tg.kind === 'spam')!.name).toBe(t('folder.spam'))
  expect(targets.find((tg) => tg.kind === 'trash')!.name).toBe(t('folder.trash'))
  const trashed = moveToTargets(thread(['TRASH', 'SPAM']), labels, t).map((tg) => tg.kind)
  expect(trashed).not.toContain('trash')
  expect(trashed).not.toContain('spam')
})

test('filterTargets is a trimmed, case-insensitive substring match; empty query passes through', () => {
  const targets = moveToTargets(thread(['INBOX']), labels, t)
  expect(filterTargets(targets, '')).toEqual(targets)
  expect(filterTargets(targets, '  rece ')).toEqual([targets[0]])
  expect(filterTargets(targets, 'TRAV').map((tg) => tg.id)).toEqual(['Label_2'])
  expect(filterTargets(targets, 'zzz')).toEqual([])
})

test('stepActiveIndex clamps at both ends and survives an empty list', () => {
  expect(stepActiveIndex(3, 0, 1)).toBe(1)
  expect(stepActiveIndex(3, 2, 1)).toBe(2)
  expect(stepActiveIndex(3, 0, -1)).toBe(0)
  expect(stepActiveIndex(0, 0, 1)).toBe(0)
})

// The component renders exactly what these helpers return, so the target set
// above is also the menu's content contract.
const _typecheckOnly: MoveTarget = { id: 'INBOX', name: 'Inbox', kind: 'inbox' }
void _typecheckOnly
```

- [ ] Run it and confirm the expected failure:

```bash
npx vitest run tests/move-to.test.ts
```

Expected: `Error: Failed to load ... '../src/renderer/src/lib/moveTo'` (module does not exist).

- [ ] Create `src/renderer/src/lib/moveTo.ts`:

```ts
// Pure data layer for the "Move to" menu (wave 3: `v` / Ctrl+Shift+V).
// Mirrors Gmail's Move-to: Inbox (only when the thread left it), user labels
// the thread doesn't already carry, then Spam and Trash. The component just
// renders these; App maps a picked target onto api.moveThread / api.reportSpam.

import type { LabelRow, ThreadRow } from '../../../shared/types'
import type { TFunction } from '../i18n'

export type MoveTargetKind = 'inbox' | 'label' | 'spam' | 'trash'

export interface MoveTarget {
  /** Gmail label id: 'INBOX', 'SPAM', 'TRASH', or a user label id. */
  id: string
  /** Localized display name; user-label names pass through untranslated. */
  name: string
  kind: MoveTargetKind
}

export function moveToTargets(thread: ThreadRow, labels: LabelRow[], t: TFunction): MoveTarget[] {
  const targets: MoveTarget[] = []
  if (!thread.labelIds.includes('INBOX')) targets.push({ id: 'INBOX', name: t('folder.inbox'), kind: 'inbox' })
  for (const l of labels) {
    if (l.type !== 'user') continue
    if (thread.labelIds.includes(l.id)) continue
    targets.push({ id: l.id, name: l.name, kind: 'label' })
  }
  if (!thread.labelIds.includes('SPAM')) targets.push({ id: 'SPAM', name: t('folder.spam'), kind: 'spam' })
  if (!thread.labelIds.includes('TRASH')) targets.push({ id: 'TRASH', name: t('folder.trash'), kind: 'trash' })
  return targets
}

export function filterTargets(targets: MoveTarget[], query: string): MoveTarget[] {
  const q = query.trim().toLowerCase()
  if (!q) return targets
  return targets.filter((tg) => tg.name.toLowerCase().includes(q))
}

/** Clamped (non-wrapping) arrow-key navigation over the filtered list. */
export function stepActiveIndex(count: number, current: number, delta: 1 | -1): number {
  if (count === 0) return 0
  return Math.min(count - 1, Math.max(0, current + delta))
}
```

- [ ] Run the pure tests; green:

```bash
npx vitest run tests/move-to.test.ts
```

- [ ] Add the i18n keys. `en.ts`, new section directly after the wave-3 toasts section:

```ts
  // --- move-to menu ---
  'moveTo.title': 'Move to',
  'moveTo.filterPlaceholder': 'Search folders and labels',
  'moveTo.empty': 'No matches',
  'toast.movedTo': 'Moved to {name}',
```

`nl.ts`, same position:

```ts
  // --- move-to menu ---
  'moveTo.title': 'Verplaatsen naar',
  'moveTo.filterPlaceholder': 'Zoek in mappen en labels',
  'moveTo.empty': 'Geen resultaten',
  'toast.movedTo': 'Verplaatst naar {name}',
```

- [ ] Create `src/renderer/src/components/MoveToMenu.tsx`:

```tsx
import { useEffect, useMemo, useRef, useState } from 'react'
import type { LabelRow, ThreadRow } from '../../../shared/types'
import { useT } from '../i18n'
import { filterTargets, moveToTargets, stepActiveIndex, type MoveTarget } from '../lib/moveTo'

// Modal "Move to" menu (wave 3: `v` / Ctrl+Shift+V). Same overlay pattern as
// ShortcutCheatSheet (fixed backdrop, click-outside closes) with LabelsMenu's
// capture-phase Escape + stopPropagation so App's bubble-phase router never
// sees the keystroke. The filter input holds focus, so the router is doubly
// inert while the menu is open (inInput + uiState.overlayOpen); ArrowUp/Down
// and Enter are handled right on the input.
export function MoveToMenu({
  thread,
  labels,
  onMove,
  onClose,
}: {
  thread: ThreadRow
  labels: LabelRow[]
  onMove: (target: MoveTarget) => void
  onClose: () => void
}) {
  const t = useT()
  const [query, setQuery] = useState('')
  const [active, setActive] = useState(0)
  const inputRef = useRef<HTMLInputElement>(null)
  const all = useMemo(() => moveToTargets(thread, labels, t), [thread, labels, t])
  const shown = filterTargets(all, query)
  // Re-clamp after the filter shrinks under the cursor.
  const activeIndex = Math.min(active, Math.max(0, shown.length - 1))

  useEffect(() => {
    inputRef.current?.focus()
  }, [])

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      e.stopPropagation()
      onClose()
    }
    document.addEventListener('keydown', onKeyDown, { capture: true })
    return () => document.removeEventListener('keydown', onKeyDown, { capture: true })
  }, [onClose])

  const pick = (target: MoveTarget) => {
    onMove(target)
    onClose()
  }

  return (
    <div className="fixed inset-0 z-30 grid place-items-center bg-black/40" onClick={onClose}>
      <div
        role="dialog"
        aria-label={t('moveTo.title')}
        onClick={(e) => e.stopPropagation()}
        className="w-[360px] rounded-2xl p-4"
        style={{ background: 'var(--surface-raised)', color: 'var(--text-1)', boxShadow: '0 8px 28px rgba(0,0,0,.35)' }}
      >
        <h2 style={{ fontSize: 14, fontWeight: 600, marginBottom: 8 }}>{t('moveTo.title')}</h2>
        <input
          ref={inputRef}
          value={query}
          onChange={(e) => {
            setQuery(e.target.value)
            setActive(0)
          }}
          onKeyDown={(e) => {
            if (e.key === 'ArrowDown') {
              e.preventDefault()
              setActive(stepActiveIndex(shown.length, activeIndex, 1))
            } else if (e.key === 'ArrowUp') {
              e.preventDefault()
              setActive(stepActiveIndex(shown.length, activeIndex, -1))
            } else if (e.key === 'Enter' && shown[activeIndex]) {
              e.preventDefault()
              pick(shown[activeIndex])
            }
          }}
          placeholder={t('moveTo.filterPlaceholder')}
          aria-label={t('moveTo.filterPlaceholder')}
          className="mb-2 w-full rounded-md border border-[var(--hairline-strong)] bg-[var(--surface)] px-2 py-1.5 text-[13px] text-[var(--text-1)]"
        />
        <div className="max-h-[320px] overflow-y-auto">
          {shown.length === 0 && (
            <div className="px-2 py-1.5 text-[13px] text-[var(--text-2)]">{t('moveTo.empty')}</div>
          )}
          {shown.map((target, i) => (
            <button
              key={target.id}
              type="button"
              onClick={() => pick(target)}
              className={`flex w-full items-center rounded-md px-2 py-1.5 text-left text-[13px] text-[var(--text-1)] hover:bg-[var(--hover)]${
                i === activeIndex ? ' bg-[var(--hover)]' : ''
              }`}
            >
              {target.name}
            </button>
          ))}
        </div>
      </div>
    </div>
  )
}
```

- [ ] Wire App.tsx. Six edits:

  1. Imports: `import { MoveToMenu } from './components/MoveToMenu'` and `import type { MoveTarget } from './lib/moveTo'`.

  2. State, directly after `const [cheatSheetOpen, setCheatSheetOpen] = useState(false)`:

```ts
  const [moveToOpen, setMoveToOpen] = useState(false)
```

  3. Handler, directly after the `dropOnLabel` handler (it reuses the same remove-label derivation):

```ts
  // Executes a Move-to pick. Spam goes through the dedicated reportSpam
  // action (+SPAM −INBOX); everything else through thread:move, removing the
  // current view's label like dropOnLabel does (never the synthetic
  // ALL/ARCHIVE views). Any move takes the thread out of the current view,
  // so the reader closes.
  const moveOpenThreadTo = (threadId: string, target: MoveTarget) =>
    withAccount(async (accountId) => {
      if (target.kind === 'spam') {
        await api.reportSpam(accountId, threadId)
      } else {
        const removeLabel = view.kind === 'inbox' ? 'INBOX' : view.kind === 'label' ? view.labelId : null
        const removeReal = removeLabel && removeLabel !== 'ALL' && removeLabel !== 'ARCHIVE' ? removeLabel : null
        await api.moveThread(accountId, threadId, target.id, removeReal)
      }
      setOpenedThread((cur) => (cur?.thread.id === threadId ? null : cur))
      setToast(t('toast.movedTo', { name: target.name }))
    })
```

  4. Extend the `ShortcutAction` union in `lib/shortcuts.ts` with `| 'moveTo'`, add `moveToOpen,` to the `shortcutCtxRef` initializer AND assignment, and extend the router call's overlay expression from `overlayOpen: ctx.cheatSheetOpen` to:

```ts
            overlayOpen: ctx.cheatSheetOpen || ctx.moveToOpen,
```

(If Wave 2 already extended this expression, append `|| ctx.moveToOpen` to it.)

  5. Dispatch case after `case 'deleteForever':`'s `break` (`setMoveToOpen` is a stable setState — no ref threading needed):

```ts
        case 'moveTo':
          if (ctx.openedThread) setMoveToOpen(true)
          break
```

  6. Render, directly after the `{cheatSheetOpen && ( <ShortcutCheatSheet ... /> )}` block:

```tsx
      {moveToOpen && openedThread && (
        <MoveToMenu
          thread={openedThread.thread}
          labels={labels}
          onMove={(target) => moveOpenThreadTo(openedThread.thread.id, target)}
          onClose={() => setMoveToOpen(false)}
        />
      )}
```

- [ ] Run everything; all green:

```bash
npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/lib/moveTo.ts src/renderer/src/components/MoveToMenu.tsx src/renderer/src/App.tsx src/renderer/src/lib/shortcuts.ts src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/move-to.test.ts
git commit -m "feat: add a move-to menu for the open thread"
```

---

### Task 4: Print the open conversation (Ctrl+P)

A pure `buildPrintDocument(thread, messages, t)` in a new `src/renderer/src/lib/printDocument.ts` renders the open thread to a self-contained HTML document, reusing the reader's safety rails: `stripActiveMarkup` (from `src/shared/html.ts`) on HTML bodies, full escaping on text bodies and every header line, and a script-less CSP. Unlike the reader iframe, remote images are allowed (`img-src * data:`) — printing is an explicit user action on a conversation the user is already looking at. The main process gets a `thread:print` handler that renders the document in a hidden, sandboxed BrowserWindow via a `data:` URL and opens the system print dialog; the window is destroyed when the dialog resolves either way. Header lines reuse the existing `reader.fromLine` / `reader.toLine` / `reader.ccLine` / `common.noSubject` keys — no new user-visible strings, no new i18n keys.

**Files:**

- Create: `src/renderer/src/lib/printDocument.ts`
- Modify: `src/main/ipc.ts`
- Modify: `src/renderer/src/api.ts`
- Modify: `src/renderer/src/App.tsx`
- Modify: `src/renderer/src/lib/shortcuts.ts` (one union member)
- Test: Create `tests/print-document.test.ts`

**Interfaces:**

- Consumes:
  - `stripActiveMarkup(html: string): string` from `src/shared/html.ts`; `displayName(addr)`, `emailOf(addr)` from `src/shared/address.ts`
  - `type MessageRow` (`from`, `to`, `cc`, `date`, `headerDate`, `bodyHtml`, `bodyText`), `type ThreadRow` from `src/shared/types.ts`; `type TFunction` (type-only)
  - `BrowserWindow` (already imported in `src/main/ipc.ts`)
  - In App.tsx: `openedThread` (`{ thread, messages }`), `t`, `alert(t('error.action', ...))` failure pattern
- Produces:
  - `export function buildPrintDocument(thread: ThreadRow, messages: MessageRow[], t: TFunction): string`
  - IPC channel `thread:print` (html: string); `api.printThread(html: string)`
  - `ShortcutAction` gains `'print'`; App handler `printOpenThread()` + dispatch case

**Steps:**

- [ ] Write the failing test `tests/print-document.test.ts`:

```ts
import { expect, test } from 'vitest'
import { t } from '../src/renderer/src/i18n'
import { buildPrintDocument } from '../src/renderer/src/lib/printDocument'
import type { MessageRow, ThreadRow } from '../src/shared/types'

function msg(partial: Partial<MessageRow> & { id: string }): MessageRow {
  return {
    threadId: 't1',
    from: 'Ada <ada@x.com>',
    to: 'me@x.com',
    cc: '',
    subject: 's',
    date: 1_700_000_000_000,
    headerDate: null,
    messageIdHeader: '',
    referencesHeader: '',
    bodyHtml: null,
    bodyText: null,
    attachments: [],
    labelIds: [],
    ...partial,
  }
}
function thread(subject: string): ThreadRow {
  return { id: 't1', snippet: '', subject, participants: '', lastMessageAt: 1, unread: false, labelIds: ['INBOX'] }
}

test('the subject lands escaped in title and heading; empty falls back to (no subject)', () => {
  const doc = buildPrintDocument(thread('Q3 <review>'), [msg({ id: 'm1', bodyText: 'hi' })], t)
  expect(doc).toContain('<title>Q3 &lt;review&gt;</title>')
  expect(doc).toContain('<h1>Q3 &lt;review&gt;</h1>')
  const untitled = buildPrintDocument(thread(''), [msg({ id: 'm1', bodyText: 'hi' })], t)
  expect(untitled).toContain(`<h1>${t('common.noSubject')}</h1>`)
})

test('header lines are the localized reader lines, escaped; cc only when present', () => {
  const doc = buildPrintDocument(thread('s'), [msg({ id: 'm1', cc: 'x@y.z', bodyText: 'hi' })], t)
  expect(doc).toContain('from: Ada &lt;ada@x.com&gt;')
  expect(doc).toContain(t('reader.toLine', { value: 'me@x.com' }))
  expect(doc).toContain(t('reader.ccLine', { value: 'x@y.z' }))
  const noCc = buildPrintDocument(thread('s'), [msg({ id: 'm1', bodyText: 'hi' })], t)
  expect(noCc).not.toContain('cc:')
})

test('HTML bodies keep their markup but lose <meta>/<base> refresh tricks', () => {
  const doc = buildPrintDocument(
    thread('s'),
    [msg({ id: 'm1', bodyHtml: '<meta http-equiv="refresh" content="0"><base href="https://evil"><p>Hello</p>' })],
    t,
  )
  expect(doc).toContain('<p>Hello</p>')
  expect(doc).not.toContain('http-equiv="refresh"')
  expect(doc).not.toContain('<base href="https://evil"')
})

test('text bodies are escaped inside <pre>', () => {
  const doc = buildPrintDocument(thread('s'), [msg({ id: 'm1', bodyText: 'a < b & <script>' })], t)
  expect(doc).toContain('<pre>a &lt; b &amp; &lt;script&gt;</pre>')
})

test('every message becomes one section; the document carries a script-less CSP', () => {
  const doc = buildPrintDocument(
    thread('s'),
    [msg({ id: 'm1', bodyText: 'one' }), msg({ id: 'm2', bodyText: 'two' })],
    t,
  )
  expect(doc.match(/<section>/g)).toHaveLength(2)
  expect(doc).toContain("default-src 'none'")
  expect(doc).toContain('img-src * data:')
})
```

- [ ] Run it and confirm the expected failure:

```bash
npx vitest run tests/print-document.test.ts
```

Expected: `Error: Failed to load ... '../src/renderer/src/lib/printDocument'` (module does not exist).

- [ ] Create `src/renderer/src/lib/printDocument.ts`:

```ts
// Printable document for the open conversation (wave 3: Ctrl+P, outlook
// scheme). Pure — App builds the HTML with the translator and ships it over
// thread:print; a hidden main-process window renders it and opens the system
// print dialog. Bodies reuse the reader's safety rails: stripActiveMarkup for
// HTML (no <meta>/<base> refresh or re-target tricks), escaping for text and
// every header line. Same script-less CSP as the reader iframe, but remote
// images are allowed — printing is an explicit user action on a conversation
// the user is looking at.

import { stripActiveMarkup } from '../../../shared/html'
import { displayName, emailOf } from '../../../shared/address'
import type { MessageRow, ThreadRow } from '../../../shared/types'
import type { TFunction } from '../i18n'

function esc(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
}

export function buildPrintDocument(thread: ThreadRow, messages: MessageRow[], t: TFunction): string {
  const subject = thread.subject || t('common.noSubject')
  const sections = messages.map((m) => {
    const name = displayName(m.from)
    const email = emailOf(m.from)
    const when = new Date(m.headerDate ?? m.date).toLocaleString()
    return [
      '<section>',
      '<div class="hdr">',
      `<div><strong>${esc(t('reader.fromLine', { name, email }))}</strong></div>`,
      `<div>${esc(t('reader.toLine', { value: m.to }))}</div>`,
      m.cc ? `<div>${esc(t('reader.ccLine', { value: m.cc }))}</div>` : '',
      `<div>${esc(when)}</div>`,
      '</div>',
      m.bodyHtml !== null ? stripActiveMarkup(m.bodyHtml) : `<pre>${esc(m.bodyText ?? '')}</pre>`,
      '</section>',
    ].join('')
  })
  return [
    '<!doctype html><html><head><meta charset="utf-8">',
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src * data:; style-src 'unsafe-inline'">`,
    `<title>${esc(subject)}</title>`,
    '<style>',
    'body{margin:24px;font-family:system-ui;font-size:13px;line-height:1.6;color:#202124}',
    'h1{font-size:18px;margin:0 0 16px}',
    'section{border-top:1px solid #ddd;padding:12px 0}',
    '.hdr{margin-bottom:10px;color:#5f6368}',
    'pre{white-space:pre-wrap;font-family:inherit}',
    'img{max-width:100%}',
    '</style></head><body>',
    `<h1>${esc(subject)}</h1>`,
    ...sections,
    '</body></html>',
  ].join('')
}
```

- [ ] Run the pure tests; green:

```bash
npx vitest run tests/print-document.test.ts
```

- [ ] Add the handler in `src/main/ipc.ts`, directly after the `thread:setImportant` handler from Task 1:

```ts
  // Print (wave 3): the renderer builds the printable HTML (lib/printDocument
  // — script-less CSP baked into the document); a hidden sandboxed window
  // renders it and opens the system print dialog. The data: URL keeps the
  // content off disk. Destroyed when the dialog resolves either way; if
  // Chromium never calls back (never observed), the stray hidden window lives
  // until app quit — accepted.
  ipcMain.handle('thread:print', async (_e, html: string) => {
    const win = new BrowserWindow({
      show: false,
      webPreferences: { sandbox: true, contextIsolation: true, nodeIntegration: false },
    })
    try {
      await win.loadURL(`data:text/html;charset=utf-8,${encodeURIComponent(html)}`)
      win.webContents.print({ printBackground: true }, () => win.destroy())
    } catch (e) {
      win.destroy()
      throw e
    }
  })
```

- [ ] Add the wrapper in `src/renderer/src/api.ts`, after `setThreadImportant`:

```ts
  printThread: (html: string) => invoke<void>('thread:print', html),
```

- [ ] Wire App.tsx. Extend the `ShortcutAction` union with `| 'print'`; import `buildPrintDocument` from `./lib/printDocument`; add the handler after `moveOpenThreadTo`:

```ts
  const printOpenThread = () => {
    if (!openedThread) return
    void api
      .printThread(buildPrintDocument(openedThread.thread, openedThread.messages, t))
      .catch((e) => alert(t('error.action', { error: String(e) })))
  }
```

Add `printOpenThread,` to the `shortcutCtxRef` initializer AND assignment, then the dispatch case after `case 'moveTo':`'s `break`:

```ts
        case 'print':
          ctx.printOpenThread()
          break
```

- [ ] Run everything; all green:

```bash
npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/lib/printDocument.ts src/main/ipc.ts src/renderer/src/api.ts src/renderer/src/App.tsx src/renderer/src/lib/shortcuts.ts tests/print-document.test.ts
git commit -m "feat: print the open conversation from a shortcut"
```

---

### Task 5: Sync now (F9)

F9 triggers the sync loop's existing tick — the real thing, not a sibling: one pass of delta + label sync for every connected account, snooze wake, and the backfill pump, with the existing no-overlap guard intact. `startSyncLoop` (in `src/main/sync/loop.ts`) returns `{ timer, tickNow }` instead of a bare timer; `index.ts` stores `tickNow` on the context (`ctx.syncNow`) so the `sync:now` IPC handler — registered earlier, in `registerIpc` — can call it lazily. The renderer fires-and-forgets and shows a toast; results stream in through the normal `store-changed` broadcasts.

**Files:**

- Modify: `src/main/sync/loop.ts`
- Modify: `src/main/context.ts`
- Modify: `src/main/index.ts`
- Modify: `src/main/ipc.ts`
- Modify: `src/renderer/src/api.ts`
- Modify: `src/renderer/src/App.tsx`
- Modify: `src/renderer/src/lib/shortcuts.ts` (one union member)
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts`
- Test: `tests/sync-loop.test.ts` (extend + adapt)

**Interfaces:**

- Consumes:
  - `startSyncLoop(ctx, clientForAccount, hooks, deltaMs?, backfillGapMs?)` — currently returns `NodeJS.Timeout`; its module-level `deltaTickRunning` / `backfilling` guards
  - `AppContext` in `src/main/context.ts`; the `startSyncLoop(...)` call in `src/main/index.ts` (~line 144)
  - The existing test `'startSyncLoop does not start a new delta pass while one is still in flight'` in `tests/sync-loop.test.ts` (destructures the return — must be adapted)
- Produces:
  - `export interface SyncLoopHandle { timer: NodeJS.Timeout; tickNow: () => void }`; `startSyncLoop` now returns it (same tick closure for interval and on-demand, so the guards apply to both)
  - `AppContext` gains `syncNow?: () => void` (set by index.ts after the loop starts)
  - IPC channel `sync:now`; `api.syncNow()`
  - `ShortcutAction` gains `'syncNow'`; App dispatch case + toast; i18n key `toast.syncNow`

**Steps:**

- [ ] Extend `tests/sync-loop.test.ts` (failing first). Two edits:

  1. In the existing overlap test, change `const timer = startSyncLoop(...)` to `const { timer } = startSyncLoop(...)` (the `finally { clearInterval(timer) }` stays).

  2. Append:

```ts
test('tickNow runs a pass on demand but never doubles one in flight', async () => {
  vi.useFakeTimers()
  const db = openDb(':memory:')
  const a = upsertAccount(db, 'a@x.com', Buffer.from('rt')).id
  setHistoryId(db, a, '1')

  let calls = 0
  let releaseFirstCall: (() => void) | undefined
  const firstCallGate = new Promise<void>((resolve) => {
    releaseFirstCall = resolve
  })
  const client = stubClient({
    listHistory: async () => {
      calls++
      if (calls === 1) await firstCallGate
      return { historyId: '2', history: [] }
    },
  })
  const ctx = { db, broadcast: () => {} } as unknown as AppContext

  // Interval effectively never fires: only tickNow drives passes here.
  const { timer, tickNow } = startSyncLoop(ctx, () => client, { onNewMail: () => {}, onSnoozeWake: () => {} }, 1_000_000, 1_000_000)
  try {
    expect(calls).toBe(1) // the initial tick's (hanging) pass

    // Demand a sync while the first pass is still in flight: guarded, no overlap.
    tickNow()
    await vi.advanceTimersByTimeAsync(0)
    expect(calls).toBe(1)

    // Once the first pass finishes, tickNow starts a fresh pass immediately.
    releaseFirstCall!()
    await vi.advanceTimersByTimeAsync(0)
    tickNow()
    await vi.advanceTimersByTimeAsync(0)
    expect(calls).toBe(2)
  } finally {
    clearInterval(timer)
  }
})
```

- [ ] Run it and confirm the expected failures:

```bash
npx vitest run tests/sync-loop.test.ts
```

Expected: the adapted overlap test fails (`timer` destructured from a `NodeJS.Timeout` is `undefined` → `clearInterval` type error at typecheck; at runtime the destructure yields undefined) and the new test fails with `tickNow is not a function`.

- [ ] Implement in `src/main/sync/loop.ts`. Add above `startSyncLoop`:

```ts
export interface SyncLoopHandle {
  timer: NodeJS.Timeout
  /**
   * Runs one full pass immediately (F9 / sync-now): delta + labels for every
   * connected account, snooze wake, backfill pump. Same closure the interval
   * calls, so the no-overlap guards apply — a pass already in flight is not
   * doubled, the demand just falls through to it.
   */
  tickNow: () => void
}
```

Change `startSyncLoop`'s return type to `SyncLoopHandle` and its last two lines from

```ts
  tick()
  return setInterval(tick, deltaMs)
```

to:

```ts
  tick()
  return { timer: setInterval(tick, deltaMs), tickNow: tick }
}
```

- [ ] Run the loop tests; green:

```bash
npx vitest run tests/sync-loop.test.ts
```

- [ ] Add the context field in `src/main/context.ts`, inside `AppContext`:

```ts
  /**
   * Runs a full sync pass on demand (F9 / sync-now). Set by index.ts once the
   * sync loop exists; the 'sync:now' IPC handler reads it lazily, so handler
   * registration order doesn't matter.
   */
  syncNow?: () => void
```

- [ ] Wire `src/main/index.ts`: capture the handle and store the tick. Change the `startSyncLoop(ctx, ...)` statement (~line 144) to assign (only the `const syncLoop =` prefix and the trailing `ctx.syncNow` line are new; the hooks object stays byte-for-byte as it is today):

```ts
    const syncLoop = startSyncLoop(ctx, (accountId) => clientFor(ctx, accountId), {
      onNewMail: (accountId, news) => {
        const account = listAccounts(ctx.db).find((a) => a.id === accountId)
        if (account) notifier(account, news)
      },
      onSnoozeWake: (accountId, threadId, subject) => {
        const account = listAccounts(ctx.db).find((a) => a.id === accountId)
        if (account) notifier(account, [{ threadId, messageId: '', from: '⏰ Snoozed', subject, snippet: 'is back in your inbox' }])
      },
    })
    ctx.syncNow = syncLoop.tickNow
```

- [ ] Add the IPC handler in `src/main/ipc.ts`, directly after the `sync:status` handler:

```ts
  // F9 / sync-now (wave 3): fire-and-forget — the tick broadcasts
  // store-changed events as results land, exactly like a scheduled pass.
  ipcMain.handle('sync:now', () => {
    ctx.syncNow?.()
  })
```

- [ ] Add the wrapper in `src/renderer/src/api.ts`, after `syncStatus`:

```ts
  syncNow: () => invoke<void>('sync:now'),
```

- [ ] Add the i18n key to the wave-3 toasts section. `en.ts`:

```ts
  'toast.syncNow': 'Checking for new mail…',
```

`nl.ts`, same position:

```ts
  'toast.syncNow': 'Controleren op nieuwe e-mail…',
```

- [ ] Wire App.tsx: extend the `ShortcutAction` union with `| 'syncNow'` and add the dispatch case after `case 'print':`'s `break` (no ctxRef entry needed — `api` and `setToast` are stable, `t` is already captured by the listener):

```ts
        case 'syncNow':
          void api.syncNow()
          setToast(t('toast.syncNow'))
          break
```

- [ ] Run everything; all green:

```bash
npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/main/sync/loop.ts src/main/context.ts src/main/index.ts src/main/ipc.ts src/renderer/src/api.ts src/renderer/src/App.tsx src/renderer/src/lib/shortcuts.ts src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/sync-loop.test.ts
git commit -m "feat: run a sync pass on demand over ipc"
```

---

### Task 6: Bind everything in both schemes — table rows, Delete pin, cheat sheet, router tests

Add the wave-3 rows to `gmailBindings` and `outlookBindings`, apply the final-review constraint on the outlook Delete pair (**plain Delete must declare `shift: false`** — chord matching is shift-agnostic when `shift` is undeclared and first-match-wins, so an undeclared plain-Delete row would swallow Shift+Delete; the Shift+Delete row is ALSO ordered first, belt and braces), and add the descKey i18n pairs. The cheat sheet needs no code: it renders straight from the tables, and Wave 1's coverage tests (`cheatSheetGroups covers every binding of both real tables`, `every binding descKey of both schemes exists in en`) automatically extend to the new rows once the en keys exist.

**Files:**

- Modify: `src/renderer/src/lib/shortcuts.ts` (table rows only — the union members all landed in Tasks 1–5)
- Modify: `src/renderer/src/i18n/en.ts`, `src/renderer/src/i18n/nl.ts`
- Test: Create `tests/shortcuts-wave3.test.ts`

**Interfaces:**

- Consumes (Wave-1 engine, unchanged):
  - `routeShortcut(input, pending): RouteResult`; `chordMatches` semantics: match on the produced `e.key` character; `shift` compared only when declared; `ctrl` ≡ Ctrl-or-Meta; alt never matches
  - `gmailBindings` / `outlookBindings` table order = first-match-wins
  - `ShortcutUiState` (Wave-1 fields `hasOpenThread`, `canArchive`, `hasSearchQuery`, `composerOpen`, `overlayOpen`, `inSettings` — extend the test fixtures with any Wave-2 additions; typecheck flags the exact spot)
- Produces: 6 new gmail rows, 5 new/changed outlook rows, 8 descKey i18n pairs. No signature changes anywhere.

**Steps:**

- [ ] Write the failing test `tests/shortcuts-wave3.test.ts`:

```ts
import { expect, test } from 'vitest'
import {
  routeShortcut,
  type ShortcutAction,
  type ShortcutInput,
  type ShortcutUiState,
} from '../src/renderer/src/lib/shortcuts'

// If Wave 2 added fields to ShortcutUiState, extend these fixtures with those
// fields' neutral values — typecheck points at exactly this spot.
const base: ShortcutUiState = {
  hasOpenThread: false,
  canArchive: false,
  hasSearchQuery: false,
  composerOpen: false,
  overlayOpen: false,
  inSettings: false,
}
const open: ShortcutUiState = { ...base, hasOpenThread: true, canArchive: true }

function input(partial: Partial<ShortcutInput> & { key: string }): ShortcutInput {
  return {
    key: partial.key,
    shiftKey: partial.shiftKey ?? false,
    ctrlKey: partial.ctrlKey ?? false,
    metaKey: partial.metaKey ?? false,
    altKey: partial.altKey ?? false,
    inInput: partial.inInput ?? false,
    shortcutsEnabled: partial.shortcutsEnabled ?? true,
    scheme: partial.scheme ?? 'gmail',
    platform: partial.platform ?? 'linux',
    now: partial.now ?? 1_000,
    uiState: partial.uiState ?? base,
  }
}
function route(partial: Partial<ShortcutInput> & { key: string }): ShortcutAction | null {
  return routeShortcut(input(partial), null).action
}

// --- gmail scheme ---

test('! reports spam on the open thread (produced character, shift ignored)', () => {
  expect(route({ key: '!', shiftKey: true, uiState: open })).toBe('reportSpam')
  expect(route({ key: '!', shiftKey: true })).toBeNull()
  expect(route({ key: '1', shiftKey: true, uiState: open })).toBeNull() // '1' is not '!'
})

test('m mutes the open thread', () => {
  expect(route({ key: 'm', uiState: open })).toBe('mute')
  expect(route({ key: 'm' })).toBeNull()
})

test('+ and = mark important; - marks not important', () => {
  expect(route({ key: '+', shiftKey: true, uiState: open })).toBe('markImportant')
  expect(route({ key: '=', uiState: open })).toBe('markImportant')
  expect(route({ key: '-', uiState: open })).toBe('markNotImportant')
  for (const key of ['+', '=', '-']) expect(route({ key })).toBeNull()
})

test('v opens the move-to menu', () => {
  expect(route({ key: 'v', uiState: open })).toBe('moveTo')
  expect(route({ key: 'v' })).toBeNull()
})

test('gmail scheme has no delete-forever, print or sync-now keys', () => {
  expect(route({ key: 'Delete', shiftKey: true, uiState: open })).toBeNull()
  expect(route({ key: 'F9' })).toBeNull()
  // Ctrl+P is a chord — the gmail scheme rejects it without claiming it.
  expect(routeShortcut(input({ key: 'p', ctrlKey: true, uiState: open }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

// --- outlook scheme ---

test('Shift+Delete asks to delete forever; plain Delete still trashes', () => {
  expect(route({ key: 'Delete', shiftKey: true, scheme: 'outlook', uiState: open })).toBe('deleteForever')
  expect(route({ key: 'Delete', shiftKey: false, scheme: 'outlook', uiState: open })).toBe('trash')
  expect(route({ key: 'Delete', shiftKey: true, scheme: 'outlook' })).toBeNull()
})

test('Ctrl+Shift+V opens move-to (Ctrl+Shift+letter produces the uppercase character)', () => {
  expect(route({ key: 'V', ctrlKey: true, shiftKey: true, scheme: 'outlook', uiState: open })).toBe('moveTo')
  expect(route({ key: 'V', metaKey: true, shiftKey: true, scheme: 'outlook', uiState: open })).toBe('moveTo')
  // Ctrl+V alone stays an unlisted chord: unclaimed fall-through (paste).
  expect(routeShortcut(input({ key: 'v', ctrlKey: true, scheme: 'outlook', uiState: open }), null)).toEqual({
    action: null,
    pending: null,
    preventDefault: false,
  })
})

test('Ctrl+P prints the open thread and claims the chord', () => {
  const r = routeShortcut(input({ key: 'p', ctrlKey: true, scheme: 'outlook', uiState: open }), null)
  expect(r.action).toBe('print')
  expect(r.preventDefault).toBe(true)
  expect(route({ key: 'p', ctrlKey: true, scheme: 'outlook' })).toBeNull()
})

test('F9 syncs now, with or without an open thread', () => {
  expect(route({ key: 'F9', scheme: 'outlook' })).toBe('syncNow')
  expect(route({ key: 'F9', scheme: 'outlook', uiState: open })).toBe('syncNow')
})

test('gmail single keys for spam/mute/important/move do nothing in the outlook scheme', () => {
  for (const key of ['!', 'm', '+', '=', '-', 'v']) {
    expect(route({ key, scheme: 'outlook', uiState: open })).toBeNull()
  }
})

test('wave-3 keys obey the suppression rules', () => {
  expect(route({ key: 'm', inInput: true, uiState: open })).toBeNull()
  expect(route({ key: '!', shiftKey: true, uiState: { ...open, composerOpen: true } })).toBeNull()
  expect(route({ key: 'v', uiState: { ...open, overlayOpen: true } })).toBeNull()
  expect(route({ key: 'F9', scheme: 'outlook', shortcutsEnabled: false })).toBeNull()
})
```

- [ ] Run it and confirm the expected failure:

```bash
npx vitest run tests/shortcuts-wave3.test.ts
```

Expected: assertion failures (`expected null to be 'reportSpam'`, etc.) — the actions exist in the union but no table row routes them yet.

- [ ] Add the gmail rows in `src/renderer/src/lib/shortcuts.ts` — insert into `gmailBindings` directly after the `s` → `toggleStar` row (and after any Wave-2 rows sitting there), before the `?`/`F1` cheat-sheet rows:

```ts
  // Wave 3. '!' and '+' match the PRODUCED character, so shift stays
  // undeclared (same layout-independence rule as '#'); '=' doubles for
  // important because Gmail itself binds both = and +.
  { keys: { key: '!' }, action: 'reportSpam', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.reportSpam', group: 'actions' },
  { keys: { key: 'm' }, action: 'mute', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.mute', group: 'actions' },
  { keys: { key: '+' }, action: 'markImportant', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.markImportant', group: 'actions' },
  { keys: { key: '=' }, action: 'markImportant', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.markImportant', group: 'actions' },
  { keys: { key: '-' }, action: 'markNotImportant', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.markNotImportant', group: 'actions' },
  { keys: { key: 'v' }, action: 'moveTo', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.moveTo', group: 'actions' },
```

- [ ] Update the outlook Delete pair in `outlookBindings`. Replace the existing row

```ts
  { keys: { key: 'Delete' }, action: 'trash', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.trash', group: 'actions' },
```

with:

```ts
  // Wave-3 review constraint: matching is shift-agnostic when a chord leaves
  // `shift` undeclared and the first match wins — so plain Delete MUST pin
  // `shift: false`, and Shift+Delete is ALSO ordered first (belt and braces).
  { keys: { key: 'Delete', shift: true }, action: 'deleteForever', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.deleteForever', group: 'actions' },
  { keys: { key: 'Delete', shift: false }, action: 'trash', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.trash', group: 'actions' },
```

- [ ] Add the remaining outlook rows, directly after the `Insert` → `toggleStar` row (and any Wave-2 rows), before the `?`/`F1` rows:

```ts
  // Wave 3. Ctrl+Shift+<letter> produces the UPPERCASE character in e.key, so
  // the chord declares 'V' + shift:true — the pair a real keystroke emits.
  { keys: { key: 'V', ctrl: true, shift: true }, action: 'moveTo', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.moveTo', group: 'actions' },
  { keys: { key: 'p', ctrl: true }, action: 'print', when: (ui) => ui.hasOpenThread, descKey: 'shortcuts.action.print', group: 'actions' },
  { keys: { key: 'F9' }, action: 'syncNow', descKey: 'shortcuts.action.syncNow', group: 'actions' },
```

- [ ] Add the descKey i18n pairs to the `// --- keyboard shortcuts ---` section. `en.ts`:

```ts
  'shortcuts.action.reportSpam': 'Report spam',
  'shortcuts.action.mute': 'Mute conversation',
  'shortcuts.action.markImportant': 'Mark as important',
  'shortcuts.action.markNotImportant': 'Mark as not important',
  'shortcuts.action.deleteForever': 'Delete (confirms, moves to Trash)',
  'shortcuts.action.moveTo': 'Move to folder or label',
  'shortcuts.action.print': 'Print conversation',
  'shortcuts.action.syncNow': 'Sync mail now',
```

`nl.ts`, same position:

```ts
  'shortcuts.action.reportSpam': 'Spam melden',
  'shortcuts.action.mute': 'Gesprek negeren',
  'shortcuts.action.markImportant': 'Markeren als belangrijk',
  'shortcuts.action.markNotImportant': 'Markeren als niet belangrijk',
  'shortcuts.action.deleteForever': 'Verwijderen (met bevestiging, naar Prullenbak)',
  'shortcuts.action.moveTo': 'Verplaatsen naar map of label',
  'shortcuts.action.print': 'Gesprek afdrukken',
  'shortcuts.action.syncNow': 'Nu synchroniseren',
```

- [ ] Run everything; all green (including Wave 1's cheat-sheet coverage tests, which now sweep the new rows):

```bash
npx vitest run tests/shortcuts-wave3.test.ts tests/shortcuts.test.ts tests/shortcuts-outlook.test.ts tests/shortcut-cheatsheet.test.ts && npm run typecheck && npm test
```

- [ ] Commit:

```bash
git add src/renderer/src/lib/shortcuts.ts src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts tests/shortcuts-wave3.test.ts
git commit -m "feat: bind wave-3 actions in both shortcut schemes"
```

---

## Final verification (after Task 6)

- [ ] `npm run typecheck` — clean.
- [ ] `npm test` — full suite green.
- [ ] Spec Wave-3 table cross-check:
  - Report spam — Gmail `!` ✔ (Outlook Ctrl+Alt+J deliberately descoped, see Notes) — modify `+SPAM −INBOX` + IPC + toast ✔
  - Mute — Gmail `m` ✔ — hidden `MUTE` label `+MUTE −INBOX` + IPC + toast ✔
  - Important / not important — Gmail `+`/`=` and `-` ✔ — `±IMPORTANT` + IPC + toasts ✔
  - Delete forever — Outlook Shift+Delete ✔ — confirm dialog ✔, scope conclusion applied (confirmed trash, no `threads.delete`) ✔, plain Delete pinned `shift: false` ✔
  - Move to folder/label — Gmail `v`, Outlook Ctrl+Shift+V ✔ — modal menu reusing labels data + `thread:move`/`thread:reportSpam` ✔
  - Print — Outlook Ctrl+P ✔ — pure document builder + hidden-window print IPC ✔
  - Sync now — Outlook F9 ✔ — real sync-loop tick over `sync:now` IPC, no-overlap guard preserved ✔
- [ ] Cheat sheet lists every new binding (generated from the tables; coverage tests enforce descKeys), en+nl.
- [ ] Optional manual smoke (not automatable in node vitest): open a thread, `!` → toast + thread leaves the inbox and appears under Spam; `m` → toast + thread archived; `v` → menu opens, type to filter, Enter moves + toast; switch scheme to Outlook, Shift+Delete → confirm dialog then Trash, plain Delete → straight to Trash, Ctrl+P → system print dialog with the conversation, F9 → "Checking for new mail…" toast and a visible refresh; `?` shows all new rows.

## Notes / deliberate deviations from the spec text

- **Delete forever is a confirmed trash, not `threads.delete`** (scope conclusion #1): `gmail.modify` categorically excludes permanent deletion — `users.threads.delete`/`users.messages.delete` accept only the full `https://mail.google.com/` scope, which this app deliberately does not request. The confirm dialog says so in plain language; no dead `threads.delete` code path ships.
- **Outlook Ctrl+Alt+J (spec table's spam cell) is descoped** (scope conclusion #2): the engine never claims alt chords (spec's own never-claim rule; `KeyChord` has no alt field), and the chord is classic Outlook's "mark as NOT junk" — binding it to report-spam would invert its meaning. Report spam is Gmail-scheme `!` only; the cheat sheet simply doesn't list an outlook spam key.
- **`=` binds mark-important alongside `+`**: Gmail itself documents "+ or =" — on layouts where `+` needs shift, `=` is the key under the finger. Both rows share a descKey, so the cheat sheet shows one merged row (`+ / =`).
- **No undo affordance on wave-3 toasts**: the generic undo path is Wave 2's `z` scope; spam/mute/move are recoverable through the Spam/Trash/label views, `-` undoes `+`.
- **Print allows remote images** (`img-src * data:`) unlike the reader's default-deny: printing is an explicit act on a conversation already on screen; scripts remain impossible (CSP `default-src 'none'`, sandboxed hidden window).
- **The move-to menu is shortcut-opened only** — the spec frames it as a shortcut action; a toolbar affordance is a separate feature if ever wanted.
- **`MUTE` in local `labelIds`**: the hidden label id is stored as-is after a mute; no view filters on it and delta sync reconciles it like any other label. Unmute is not in the wave-3 table and is out of scope.
