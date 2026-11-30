---
name: documenting-files
description: Use when creating a NEW source file in this repo (any .ts/.tsx under src/, tests/, or a new config file), or when a file's purpose has drifted from its header. Ensures every file opens with a short comment saying what it is and what it does, so anyone taking over the project understands each file at a glance.
---

# Documenting Files

## Overview

This project is built to be handed over. **Every source file starts with a short header comment** that tells a new maintainer, in a sentence or three, what the file *is* and what it *does* — before they read a single line of code.

The rule is about comprehension, not ceremony: not every line needs a comment, but opening any file must answer "what am I looking at?" without spelunking.

**When you add a new file, you add its header in the same change.** A file merged without a header is an unfinished change.

## The header format

A JSDoc block at the very top of the file, above the first `import`:

```ts
/**
 * <What it is, in one line.> <1–3 sentences on what it does: its responsibility
 * in the app, and anything non-obvious a reader should know.>
 */

import ...
```

Then a blank line, then the code.

- **`.ts` / `.tsx`** → `/** … */` block as above.
- **`.css`** → `/* … */` at the top.
- **`.html`** → `<!-- … -->` after the doctype.
- **Test files** → a single-line `//` header naming the behavior under test is enough: `// Tests: notifyGate — DND and quiet-hours suppression rules.`
- **`.d.ts` / triple-slash files** → put the block *above* the `/// <reference />` directive; never between directives and code.

## What a good header says

Describe the file's *role*, not a restatement of its exports. Mention the layer it lives in and any behavior that would surprise a reader.

```ts
// ✅ Good — role + behavior
/**
 * Reconciles the local SQLite mailbox with Gmail using historyId deltas.
 * Applies label/message changes from a history pull, and falls back to a full
 * inbox refresh when Gmail reports the historyId has expired (404).
 */

// ❌ Bad — just names the export, adds nothing
/**
 * delta.ts — exports applyDelta().
 */
```

Use the layer vocabulary this repo already uses (see `docs/ARCHITECTURE.md`):
`main` = Electron backend (auth, `gmail/` REST client, `store/` SQLite, `sync/` engine, IPC); `preload` = the typed bridge; `renderer` = React UI; `shared` = pure code used by both sides (must not import Electron/renderer modules).

## When you MUST write a header

- Any new `.ts`/`.tsx` file under `src/` — always.
- Any new file under `tests/` — one-line header.
- Any new config file (`*.config.ts`, etc.) — one line on what it configures.
- When you change what a file does so its existing header is now wrong — update it in the same change.

## Also update the map

`docs/ARCHITECTURE.md` lists files by directory with a one-line description. When you add a new file (or meaningfully change one's purpose), add or update its line there too — same wording as the header, trimmed to one line.

## Red flags — you are about to leave a file undocumented

- "It's a small file / obvious from the name" → names lie and files grow; the header costs one sentence.
- "I'll add headers in a cleanup pass later" → later never comes; the header ships with the file.
- "It's just a test" → still one line; a maintainer scanning `tests/` should not have to open each file.
- "The function already has a JSDoc" → that documents the symbol, not the file. Add the file-level header above it.

All of these mean: write the header now, in this change.

## Rationalization table

| Excuse | Reality |
|--------|---------|
| "Too trivial to document" | Trivial files still need identifying; one sentence is not a burden. |
| "The code is self-explanatory" | Self-explanatory to you today ≠ to the next maintainer. State the role. |
| "I'll batch all headers later" | Undocumented files are the norm the moment you skip one. Do it now. |
| "The header would just repeat the filename" | Then describe the *role and behavior*, not the filename. |
| "ARCHITECTURE.md is enough" | The in-file header is what a reader sees first; keep both. |
