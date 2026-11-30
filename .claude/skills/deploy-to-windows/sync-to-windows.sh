#!/usr/bin/env bash
#
# sync-to-windows.sh — deploy a gmail-native branch/PR/worktree into the native
# Windows checkout at C:\dev\gmail-native so it can be run and tested there.
#
# The Windows copy is a SEPARATE tree with its own node_modules (Electron-ABI
# better-sqlite3, win32 Electron binary). This script only replaces SOURCE
# files, keeps the Windows-only artifacts, deletes orphans left behind by
# renames/deletions, verifies every synced file by checksum, and records what
# was deployed in .deployed-ref.json.
#
# Usage:
#   sync-to-windows.sh                     # sync the current worktree (incl. uncommitted changes)
#   sync-to-windows.sh --pr 20             # sync PR #20's head as it exists on GitHub
#   sync-to-windows.sh --branch my-branch  # sync origin/my-branch
#   sync-to-windows.sh --path /some/wt     # sync an explicit worktree path
#
# Options:
#   --build       run `npm run build --ignore-scripts` on Windows afterwards
#                 (catches case-collision / resolution errors the Linux FS hides)
#   --launch      start dev-launch.cmd detached and tail dev-run.log
#   --restart     taskkill running electron.exe before --launch
#   --install     force `npm install` in the Windows copy
#   --no-install  never run npm install (even if package.json changed)
#   --repair      re-check/reinstall the Windows Electron binary + better-sqlite3 prebuild
#   --prune-force allow deleting more than 50 orphan files
#   --dry-run     show what would change, touch nothing
#
set -euo pipefail

REPO="${GMAIL_NATIVE_REPO:-/home/developer/projects/gmail-native}"
DEST="${GMAIL_NATIVE_WIN_DEST:-/mnt/c/dev/gmail-native}"
DEST_WIN="${GMAIL_NATIVE_WIN_PATH:-C:\\dev\\gmail-native}"
STAGE="$REPO/.claude/worktrees/win-deploy"
CACHE="$HOME/.cache/gmail-native-win-deploy"

# Files/dirs that live ONLY in the Windows copy and must never be pruned.
PRESERVE=(
  node_modules out dist dev-run.log oauth.client.json
  dev-launch.cmd run-push.cmd .deployed-ref.json
)

mode=auto ; pr="" ; branch="" ; src=""
do_build=0 ; do_launch=0 ; do_restart=0 ; do_repair=0
force_install=0 ; no_install=0 ; prune_force=0 ; dry=0

while [ $# -gt 0 ]; do
  case "$1" in
    --pr)          mode=pr     ; pr="${2:?--pr needs a number}"     ; shift 2 ;;
    --branch)      mode=branch ; branch="${2:?--branch needs a name}"; shift 2 ;;
    --path)        mode=path   ; src="${2:?--path needs a dir}"      ; shift 2 ;;
    --here|--local) mode=here  ; shift ;;
    --build)       do_build=1      ; shift ;;
    --launch)      do_launch=1     ; shift ;;
    --restart)     do_restart=1    ; shift ;;
    --repair)      do_repair=1     ; shift ;;
    --install)     force_install=1 ; shift ;;
    --no-install)  no_install=1    ; shift ;;
    --prune-force) prune_force=1   ; shift ;;
    --dry-run|-n)  dry=1           ; shift ;;
    -h|--help)     sed -n '3,30p' "$0" ; exit 0 ;;
    *) echo "unknown option: $1" >&2 ; exit 2 ;;
  esac
done

say()  { printf '\n== %s\n' "$*"; }
info() { printf '   %s\n' "$*"; }
die()  { printf '\nERROR: %s\n' "$*" >&2 ; exit 1; }
run()  { if [ "$dry" = 1 ]; then printf '   [dry-run] %s\n' "$*"; else "$@"; fi; }

[ -d "$REPO/.git" ] || die "repo not found at $REPO (set GMAIL_NATIVE_REPO)"
command -v rsync >/dev/null || die "rsync is required"

# ---------------------------------------------------------------- source ref --

resolve_pr() {
  command -v gh >/dev/null || die "gh CLI is required for --pr"
  branch="$(gh pr view "$pr" --repo lucamanuel-art/Gmail-Native --json headRefName -q .headRefName 2>/dev/null)" \
    || die "could not read PR #$pr (is gh authenticated?)"
  [ -n "$branch" ] || die "PR #$pr has no head branch"
  info "PR #$pr -> branch $branch"
}

# Check out $1 (a committish) detached in the dedicated staging worktree.
stage_ref() {
  local ref="$1" sha
  git -C "$REPO" fetch --quiet origin "$branch" 2>/dev/null || \
    info "warning: could not fetch origin/$branch — using whatever is local"
  sha="$(git -C "$REPO" rev-parse --verify "$ref" 2>/dev/null)" \
    || die "ref not found: $ref"
  # A local branch that is ahead of origin is a classic trap: --pr/--branch deploy
  # what GitHub has, so unpushed commits would silently not be tested.
  if git -C "$REPO" rev-parse --verify "$branch" >/dev/null 2>&1; then
    local ahead
    ahead="$(git -C "$REPO" rev-list --count "$ref..$branch" 2>/dev/null || echo 0)"
    if [ "$ahead" != 0 ]; then
      info "WARNING: local $branch is $ahead commit(s) AHEAD of $ref — those are NOT deployed."
      info "         push them, or deploy the worktree directly (run this from it with no --pr/--branch)."
    fi
  fi
  if [ -e "$STAGE/.git" ]; then
    git -C "$STAGE" checkout --detach --force "$sha" >/dev/null
    git -C "$STAGE" clean -qfd
  else
    git -C "$REPO" worktree add --detach --force "$STAGE" "$sha" >/dev/null
  fi
  src="$STAGE"
}

case "$mode" in
  pr)
    resolve_pr
    stage_ref "origin/$branch"
    source_label="pr#$pr ($branch)"
    ;;
  branch)
    if git -C "$REPO" rev-parse --verify "origin/$branch" >/dev/null 2>&1 || \
       git -C "$REPO" ls-remote --exit-code --heads origin "$branch" >/dev/null 2>&1; then
      stage_ref "origin/$branch"
    else
      stage_ref "$branch"
    fi
    source_label="branch $branch"
    ;;
  path|auto|here)
    [ -n "$src" ] || src="$PWD"
    git -C "$src" rev-parse --show-toplevel >/dev/null 2>&1 || \
      die "$src is not a git worktree (use --pr N or --branch NAME instead)"
    src="$(git -C "$src" rev-parse --show-toplevel)"
    branch="$(git -C "$src" rev-parse --abbrev-ref HEAD)"
    source_label="worktree $src ($branch)"
    ;;
esac

sha="$(git -C "$src" rev-parse HEAD)"
subject="$(git -C "$src" log -1 --pretty=%s)"
dirty="$(git -C "$src" status --porcelain | wc -l)"

say "Deploying $source_label"
info "commit  $(printf '%.10s' "$sha")  $subject"
[ "$dirty" -gt 0 ] && info "including $dirty uncommitted change(s) from the working tree"
info "target  $DEST_WIN"

# --------------------------------------------------------------- file list ----

fresh=0
[ -f "$DEST/package.json" ] || fresh=1
if [ "$fresh" = 1 ]; then
  say "Target looks empty — doing a first-time bootstrap"
  run mkdir -p "$DEST"
fi

list="$(mktemp)" ; orphans="$(mktemp)" ; trap 'rm -f "$list" "$orphans" "$list.a" "$list.b"' EXIT

{
  git -C "$src" ls-files
  # local, not-yet-committed files count as part of a worktree deploy
  case "$mode" in
    auto|here|path) git -C "$src" ls-files --others --exclude-standard ;;
  esac
} | grep -v '^\.claude/' | sort -u | while read -r f; do
  if [ -f "$src/$f" ]; then printf '%s\n' "$f"; fi
done > "$list"

count="$(wc -l < "$list")"
[ "$count" -gt 0 ] || die "no files to sync — is $src a gmail-native checkout?"
info "$count source files to sync"

# Detect a dependency change BEFORE overwriting the deployed manifest.
pkg_changed=0
if [ "$fresh" != 1 ]; then
  if ! diff -q "$src/package.json" "$DEST/package.json" >/dev/null 2>&1; then pkg_changed=1; fi
  if ! diff -q "$src/package-lock.json" "$DEST/package-lock.json" >/dev/null 2>&1; then pkg_changed=1; fi
  if [ "$pkg_changed" = 1 ]; then info "package.json / package-lock.json differ — deps will be installed"; fi
fi

# ------------------------------------------------------------------- rsync ----

say "Syncing source files"
if [ "$dry" = 1 ]; then
  rsync -rtn --no-perms --no-owner --no-group --itemize-changes \
    --files-from="$list" "$src/" "$DEST/" | head -40
else
  rsync -rt --no-perms --no-owner --no-group --chmod=ugo=rwX \
    --files-from="$list" "$src/" "$DEST/" \
    || die "rsync failed (is C:\\dev reachable and writable?)"
  info "copied"
fi

# ------------------------------------------------------------------ orphans ---
# Renames/deletions leave stale files behind; on Windows' case-insensitive FS a
# stale sibling that differs only by case can hijack module resolution.

say "Checking for orphan files"
( cd "$DEST" && find . -type f 2>/dev/null ) | sed 's|^\./||' | while read -r f; do
  keep=0
  for p in "${PRESERVE[@]}"; do
    case "$f" in "$p"|"$p"/*) keep=1 ;; esac
  done
  [ "$keep" = 1 ] && continue
  case "$f" in .git/*|.claude/*) continue ;; esac
  grep -qxF -- "$f" "$list" || printf '%s\n' "$f"
done > "$orphans"

n_orphans="$(wc -l < "$orphans")"
if [ "$n_orphans" = 0 ]; then
  info "none"
else
  info "$n_orphans orphan(s):"
  sed 's/^/     - /' "$orphans"
  if [ "$n_orphans" -gt 50 ] && [ "$prune_force" != 1 ]; then
    die "$n_orphans orphans is more than expected — re-run with --prune-force if that is really right"
  fi
  if [ "$dry" = 1 ]; then
    info "[dry-run] would delete the files above"
  else
    while read -r f; do rm -f -- "$DEST/$f" || info "could not delete $f"; done < "$orphans"
    find "$DEST/src" "$DEST/tests" "$DEST/docs" -type d -empty -delete 2>/dev/null || true
    info "deleted"
  fi
fi

# ------------------------------------------------------------------- verify ---
# Guards against the classic failure: the deployed tree silently holding a
# different branch than you think (stale build -> "No handler registered ...").

checksum_diff() {   # -> prints mismatching paths, one per line
  ( cd "$src"  && xargs -a "$list" -d '\n' md5sum -- ) 2>/dev/null | sort -k2 > "$list.a"
  ( cd "$DEST" && xargs -a "$list" -d '\n' md5sum -- ) 2>/dev/null | sort -k2 > "$list.b"
  diff "$list.a" "$list.b" | sed -n 's/^[<>] [0-9a-f]\{32\}  //p' | sort -u
}

if [ "$dry" != 1 ]; then
  say "Verifying deployed files (checksums)"
  bad="$(checksum_diff)"
  if [ -z "$bad" ]; then
    info "all $count files match the source"
  else
    # Usually a file that changed while we were copying (another session editing
    # the worktree) — re-copy just those and verify once more before giving up.
    info "$(printf '%s' "$bad" | wc -l) file(s) did not match; re-copying:"
    printf '%s\n' "$bad" | sed 's/^/     - /'
    printf '%s\n' "$bad" | rsync -t --no-perms --no-owner --no-group --chmod=ugo=rwX \
      --files-from=- "$src/" "$DEST/" || true
    bad="$(checksum_diff)"
    if [ -z "$bad" ]; then
      info "re-copy fixed it — all $count files now match"
    else
      printf '\nSTILL MISMATCHED:\n'
      printf '%s\n' "$bad" | sed 's/^/     - /'
      die "deployed tree does not match the source — do not trust this build"
    fi
  fi
fi

# -------------------------------------------------------- deps / native bits --

if [ "$no_install" != 1 ] && { [ "$force_install" = 1 ] || [ "$fresh" = 1 ] || [ "$pkg_changed" = 1 ]; }; then
  say "package.json changed — installing dependencies on Windows"
  if [ "$dry" = 1 ]; then
    info "[dry-run] npm install in $DEST_WIN"
  else
    ( cd "$DEST" && cmd.exe /c "cd /d $DEST_WIN && npm install --no-audit --no-fund --ignore-scripts" ) \
      || info "warning: npm install reported an error — check the output above"
    do_repair=1   # a fresh install wipes the hand-placed Electron dist / prebuild
  fi
fi

# 0 = both native bits present, 1 = something is missing
check_native() {
  local ok=0
  if [ ! -f "$DEST/node_modules/electron/dist/electron.exe" ]; then
    info "missing: node_modules/electron/dist/electron.exe" ; ok=1
  fi
  if [ ! -f "$DEST/node_modules/better-sqlite3/build/Release/better_sqlite3.node" ]; then
    info "missing: better-sqlite3 build/Release/better_sqlite3.node" ; ok=1
  fi
  return $ok
}

repair_native() {
  # Electron's postinstall is broken here (@electron/get is ESM-only -> ERR_REQUIRE_ESM),
  # and Windows has no C++ toolchain, so both native bits are installed by hand.
  mkdir -p "$CACHE"
  local ev abi bv
  ev="$(jq -r .version "$DEST/node_modules/electron/package.json" 2>/dev/null || true)"
  bv="$(jq -r .version "$DEST/node_modules/better-sqlite3/package.json" 2>/dev/null || true)"

  if [ -n "$ev" ] && [ ! -f "$DEST/node_modules/electron/dist/electron.exe" ]; then
    say "Installing Electron $ev win32-x64 binary by hand"
    local zip="$CACHE/electron-v$ev-win32-x64.zip"
    [ -f "$zip" ] || curl -fsSL -o "$zip" \
      "https://github.com/electron/electron/releases/download/v$ev/electron-v$ev-win32-x64.zip" \
      || die "download failed: electron v$ev win32-x64"
    mkdir -p "$DEST/node_modules/electron/dist"
    unzip -qo "$zip" -d "$DEST/node_modules/electron/dist"
    printf 'electron.exe' > "$DEST/node_modules/electron/path.txt"
    info "placed dist/ + path.txt"
  fi

  abi="$(cat "$DEST/node_modules/electron/abi_version" 2>/dev/null || true)"
  if [ -n "$bv" ] && [ -n "$abi" ] && [ ! -f "$DEST/node_modules/better-sqlite3/build/Release/better_sqlite3.node" ]; then
    say "Installing better-sqlite3 $bv prebuild for Electron ABI $abi"
    local tgz="$CACHE/better-sqlite3-v$bv-electron-v$abi-win32-x64.tar.gz"
    [ -f "$tgz" ] || curl -fsSL -o "$tgz" \
      "https://github.com/WiseLibs/better-sqlite3/releases/download/v$bv/better-sqlite3-v$bv-electron-v$abi-win32-x64.tar.gz" \
      || die "download failed: better-sqlite3 $bv for electron ABI $abi"
    tar -xzf "$tgz" -C "$DEST/node_modules/better-sqlite3/"
    info "placed build/Release/better_sqlite3.node (ABI $abi)"
  fi
}

if [ "$dry" != 1 ]; then
  say "Checking Windows native prerequisites"
  if check_native && [ "$do_repair" != 1 ]; then
    info "electron.exe + better_sqlite3.node present (Electron ABI $(cat "$DEST/node_modules/electron/abi_version" 2>/dev/null || echo '?'))"
  else
    repair_native
    check_native || die "native prerequisites still missing — see SKILL.md 'Manual fallbacks'"
    info "electron.exe + better_sqlite3.node OK (Electron ABI $(cat "$DEST/node_modules/electron/abi_version" 2>/dev/null || echo '?'))"
  fi

  # oauth.client.json must exist or startup throws before the window opens.
  if [ ! -f "$DEST/oauth.client.json" ]; then
    info "no oauth.client.json — writing a placeholder (real Google sign-in needs real creds)"
    printf '{"clientId":"placeholder","clientSecret":"placeholder"}\n' > "$DEST/oauth.client.json"
  fi

  # launcher script. Mirrors output to the console AND dev-run.log: cmd has no
  # tee, and PowerShell's Tee-Object writes UTF-16, which would break the greps
  # this script runs over the log below — so the log is written explicitly as
  # UTF-8 without a BOM and flushed per line. npm goes through cmd so npm.cmd
  # is used rather than the execution-policy-blocked npm.ps1.
  write_launcher() {
    {
      printf '@echo off\r\n'
      printf 'cd /d %s\r\n' "$DEST_WIN"
      sed 's/$/\r/' <<'LAUNCHER'
set ELECTRON_ENABLE_LOGGING=1
powershell -NoProfile -ExecutionPolicy Bypass -Command "$enc=New-Object Text.UTF8Encoding($false); $sw=New-Object IO.StreamWriter('dev-run.log',$false,$enc); try { cmd /c 'npm run dev --ignore-scripts' 2>&1 | ForEach-Object { Write-Host $_; $sw.WriteLine($_); $sw.Flush() } } finally { $sw.Close() }"
if errorlevel 1 (
  echo.
  echo --- exited with an error. Full log: dev-run.log
  pause
)
LAUNCHER
    } > "$DEST/dev-launch.cmd"
  }

  if [ ! -f "$DEST/dev-launch.cmd" ]; then
    write_launcher
    info "created dev-launch.cmd"
  elif grep -q 'npm run dev --ignore-scripts > dev-run.log' "$DEST/dev-launch.cmd" 2>/dev/null; then
    # Upgrade the pre-tee launcher in place. Matched on its exact old form, so
    # a hand-customised launcher is left alone.
    write_launcher
    info "upgraded dev-launch.cmd (console output now mirrors dev-run.log)"
  fi
fi

# ------------------------------------------------------------ deployed marker -

if [ "$dry" != 1 ]; then
  jq -n --arg branch "$branch" --arg sha "$sha" --arg subject "$subject" \
        --arg source "$source_label" --arg pr "$pr" --arg src "$src" \
        --arg at "$(date -Is)" --argjson dirty "$dirty" \
    '{branch:$branch, sha:$sha, subject:$subject, source:$source, pr:(if $pr=="" then null else ($pr|tonumber) end), sourcePath:$src, uncommittedChanges:$dirty, syncedAt:$at}' \
    > "$DEST/.deployed-ref.json"
  say "Deployed"
  jq -r '"   branch  \(.branch)\n   commit  \(.sha[0:10])  \(.subject)\n   synced  \(.syncedAt)"' "$DEST/.deployed-ref.json"
fi

# ------------------------------------------------------------------- build ----

if [ "$do_build" = 1 ] && [ "$dry" != 1 ]; then
  say "Building on Windows (catches case-collision / resolution errors)"
  ( cd "$DEST" && cmd.exe /c "cd /d $DEST_WIN && npm run build --ignore-scripts" ) \
    || die "Windows build FAILED — fix this before launching (a resolution error here = white screen there)"
  info "build OK"
fi

# ------------------------------------------------------------------ launch ----

if [ "$do_launch" = 1 ] && [ "$dry" != 1 ]; then
  if [ "$do_restart" = 1 ]; then
    say "Stopping running electron.exe"
    ( cd "$DEST" && cmd.exe /c "taskkill /IM electron.exe /F" ) >/dev/null 2>&1 || info "nothing to stop"
  fi
  say "Launching on Windows"
  : > "$DEST/dev-run.log"
  ( cd "$DEST" && cmd.exe /c "start \"gmail-native\" cmd /c $DEST_WIN\\dev-launch.cmd" ) >/dev/null 2>&1 || true
  info "started — watching dev-run.log for up to 60s"
  for _ in $(seq 1 30); do
    sleep 2
    if grep -q 'vite. connected\|\[vite\] connected' "$DEST/dev-run.log" 2>/dev/null; then
      info "renderer connected — window should be on the Windows desktop"
      break
    fi
    if grep -qi 'NODE_MODULE_VERSION\|Error:.*Cannot find module\|SyntaxError' "$DEST/dev-run.log" 2>/dev/null; then
      printf '\nSTARTUP ERROR in dev-run.log:\n'
      grep -i -m 10 'NODE_MODULE_VERSION\|Error\|SyntaxError' "$DEST/dev-run.log" | sed 's/^/     /'
      die "app failed to start cleanly — see $DEST_WIN\\dev-run.log"
    fi
  done
  info "log tail:"
  tail -5 "$DEST/dev-run.log" | sed 's/^/     /'
fi

say "Done"
[ "$do_launch" = 1 ] || info "run it on Windows:  $DEST_WIN\\dev-launch.cmd   (log: dev-run.log)"
