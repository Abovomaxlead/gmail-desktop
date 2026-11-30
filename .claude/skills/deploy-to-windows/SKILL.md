---
name: deploy-to-windows
description: Use when the user wants to test a gmail-native branch, PR, or worktree in the native Windows app at C:\dev\gmail-native — "pull PR X to C:\dev", "trek die PR/branch naar C:\dev", "deploy this branch to Windows", "ik wil het lokaal testen", "sync to the Windows copy", or when a Windows test run shows stale/wrong-branch behavior.
---

# Deploy a branch/PR to the Windows test app

## Why this exists

The app cannot be tested from WSL — WSLg's present path is broken on this host, so
`npm run dev` renders a white/frozen window. The working setup is a **separate native
Windows checkout at `C:\dev\gmail-native`** (`/mnt/c/dev/gmail-native` from WSL) with its
own `node_modules`: a win32 Electron binary and a `better_sqlite3.node` built for
Electron's ABI, both placed by hand because Electron's postinstall is broken here and
Windows has no C++ toolchain.

That copy is **not a git clone** — it has no `.git`, so it silently keeps whatever branch
was last copied in. This skill replaces its source files with a chosen branch/PR,
removes leftovers from the previously deployed branch, and proves by checksum that what
landed is what you asked for.

## Do this

Run the script that ships next to this file. It is idempotent — re-run it as often as
you like. From any checkout or worktree of this repo:

```bash
.claude/skills/deploy-to-windows/sync-to-windows.sh [SOURCE] [OPTIONS]
```

(Run it from the repo root of the worktree you are in. It figures out the source itself;
the Windows target is `C:\dev\gmail-native` unless `GMAIL_NATIVE_WIN_DEST` says otherwise.)

**Pick the source:**

| The user says | Command |
|---|---|
| "pull PR 20 to C:\dev" | `--pr 20` — deploys the PR head **as it exists on GitHub** |
| "deploy branch X" | `--branch worktree-X` — deploys `origin/X` |
| "test what I'm working on" / no PR mentioned | *(no source flag)* — deploys the **current worktree, including uncommitted changes** |
| a specific worktree path | `--path /home/developer/projects/gmail-native/.claude/worktrees/foo` |

Default to `--pr N` when they name a PR, and to the current worktree when they don't.
If they name a branch that has unpushed local commits, the script warns and tells you
so — surface that warning to the user and offer the worktree deploy instead.

**Useful options:**

- `--build` — run `npm run build --ignore-scripts` on Windows afterwards. **Add this
  whenever files were renamed/added**: it catches import-resolution errors that only
  exist on Windows' case-insensitive filesystem (a `Foo.tsx`/`foo.ts` collision resolves
  differently there and shows up as a white screen, while Linux tests stay green).
- `--launch` — start `dev-launch.cmd` detached and watch `dev-run.log` for
  `[vite] connected` or a startup error. Add `--restart` to kill a running `electron.exe`
  first (port 5173 / stale main process).
- `--install` / `--no-install` — force or skip `npm install` (it runs automatically when
  `package.json` or `package-lock.json` differ from what is deployed).
- `--repair` — re-check and reinstall the Windows Electron binary and the better-sqlite3
  Electron-ABI prebuild.
- `--dry-run` — show the file changes and the orphans it would delete, touch nothing.
  Good first step if the user is nervous about the target copy.
- `--prune-force` — required if more than 50 orphan files must be deleted (a big branch
  switch); read the list out to the user first.

Then tell the user to launch it: **`C:\dev\gmail-native\dev-launch.cmd`** (log:
`C:\dev\gmail-native\dev-run.log`), or run it for them with `--launch`.

The launcher mirrors output to the console **and** the log, so running it in a
terminal shows Vite/Electron output live. `cmd` has no `tee` and PowerShell's
`Tee-Object` writes UTF-16 (which would break every grep this script runs over
the log), so it writes the log explicitly as BOM-less UTF-8, flushed per line.
npm still runs via `cmd` so `npm.cmd` is used, not the policy-blocked `npm.ps1`.
A launcher still on the old `> dev-run.log 2>&1` form is upgraded in place; a
hand-customised one is left alone.

## What the script guarantees

- **Only git-tracked source is copied** (plus untracked-not-ignored files in worktree
  mode). `node_modules`, `out`, `dev-run.log`, `oauth.client.json`, `dev-launch.cmd` and
  `run-push.cmd` in the target are never touched.
- **Orphans are pruned.** Files from the previously deployed branch that no longer exist
  are deleted individually (`rm -rf` and `rsync --delete` are blocked against `/mnt/c`).
  This is what prevents "No handler registered for ..." from a stale build and Windows
  case-collision hijacks after a rename.
- **Every synced file is checksum-verified** against the source. A mismatch (e.g. another
  session edited the worktree mid-copy) triggers one re-copy; if it still mismatches the
  script fails loudly rather than leaving a half-deployed tree.
- **`.deployed-ref.json` is written** into the target with branch, sha, commit subject,
  PR number and timestamp. Read it any time to answer "what is actually deployed?" —
  `cat /mnt/c/dev/gmail-native/.deployed-ref.json`.
- Missing native prerequisites are downloaded and placed automatically (Electron
  win32-x64 zip → `node_modules/electron/dist` + `path.txt`; WiseLibs prebuild for the
  detected Electron ABI → `node_modules/better-sqlite3/build/Release`). Cached in
  `~/.cache/gmail-native-win-deploy`.

## After deploying

- **Blank/white window on the Windows build is a renderer crash, not WSLg.** Read
  `C:\dev\gmail-native\dev-run.log` first — the `INFO:CONSOLE` lines carry the real error.
- **Real Gmail sign-in needs real credentials.** If `oauth.client.json` was missing, the
  script writes a placeholder so the window can open; sign-in will fail until the real
  file is copied in.
- Source edits in WSL do **not** propagate — re-run the script after each change (Vite HMR
  then picks it up on the Windows side).
- `--pr`/`--branch` deploys are staged in a detached worktree at
  `.claude/worktrees/win-deploy`; leave it, it is reused.

## Manual fallbacks

If the automated native repair fails (no network, release moved), do it by hand:

```bash
V=$(jq -r .version /mnt/c/dev/gmail-native/node_modules/electron/package.json)
ABI=$(cat /mnt/c/dev/gmail-native/node_modules/electron/abi_version)
BV=$(jq -r .version /mnt/c/dev/gmail-native/node_modules/better-sqlite3/package.json)
# electron: unzip electron-v$V-win32-x64.zip into node_modules/electron/dist,
#           then: printf 'electron.exe' > node_modules/electron/path.txt
# sqlite:   tar -xzf better-sqlite3-v$BV-electron-v$ABI-win32-x64.tar.gz \
#             -C node_modules/better-sqlite3/
```

Use `cmd.exe`, never PowerShell, for npm on Windows — the PS execution policy blocks
`npm.ps1`. Always `--ignore-scripts` so `predev`'s `electron-rebuild` doesn't try to
compile without a toolchain.

## Red flags

| Thought | Reality |
|---|---|
| "I'll just `cp -r src` over there" | No orphan pruning, no verification — this is exactly how a stale branch keeps running. Use the script. |
| "The PR branch and my worktree are the same" | Local is often ahead of origin. `--pr` deploys GitHub's state; check the warning. |
| "It built on Linux, so it will run on Windows" | Case-insensitive FS resolves imports differently. Use `--build`. |
| "White screen — the WSLg bug again" | You are on native Windows now. Read `dev-run.log`. |
