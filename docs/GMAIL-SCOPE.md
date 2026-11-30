# Gmail full-parity scope — every control in mail.google.com vs. gmail-native (Rust/GPUI)

Snapshot: **2026-11-30**, `main` @ `2470d99` (the Rust/GPUI rewrite). Supersedes
`GMAIL-PARITY.md`, which still describes the Electron/React tree (see §14 for
what it gets wrong about the Rust app).

The goal of this document: list **every** user-facing function of Gmail web — every
button, menu item, shortcut, setting — say what pressing it does in Gmail, and
say whether the app has it. It is a catalogue to decide from ("keep / change /
drop"), not a plan.

Gmail behaviour is from Gmail web as of late 2026 (incl. Google's published
shortcut list and Gemini feature list). App status is from reading the Rust
sources; nothing was executed.

## Legend

**App** column

| Mark | Meaning |
|------|---------|
| ✓ | Present and wired end-to-end through `MailBackend`. |
| ◐ | Present with a limitation (stated in the row). |
| ⌨ | Works, but only reachable by keyboard shortcut — no button or menu item. |
| ✗ | Missing. |
| ＋ | App-native: Gmail has no such thing (or a weaker one). |

**Feasibility** column (only filled where the app is ◐/✗)

| Mark | Meaning |
|------|---------|
| ✅ | Buildable with the scopes the app already requests. |
| 🔑 | Needs a new OAuth scope → every account reconnects once. |
| 🛠 | Needs a service beyond the app (timer that must run, relay, translation/AI API). |
| ⛔ | No Google API exposes it. Fake it locally, or drop it. |

Current scopes (`crates/google/src/auth/oauth.rs`): `gmail.modify`,
`gmail.settings.basic`, `directory.readonly`, `drive.metadata.readonly`,
`calendar.readonly`.

---

## 1. What the app already has (summary)

Everything in this list is real code with tests; there are no `todo!()`, stubs, or
dead buttons in the tree. All 90 `MailBackend` methods have a UI call site.

| Area | Present today |
|------|---------------|
| Accounts | Multi-account (OAuth PKCE, DPAPI tokens), switcher with per-account unread + status dot, add / reconnect / remove / reorder, per-account color, mute, badge, notification sound. Reconnect strip + modal. |
| Sync | SQLite source of truth; History-API delta every **45 s** (polling only); backfill `newer_than:90d` (hard-coded); offline queue for single-thread actions; outbox with retry. |
| Navigation | App rail (Mail / Calendar / Chat / Meet — the last three are embedded WebView2 panes), collapsible sidebar, 14 system views (Inbox, Starred, Important, Snoozed, Sent, Drafts, Archive, All Mail, Spam, Trash, Social, Updates, Forums, Promotions) with counts and per-view hide toggles, nested user labels with colors. |
| List | Date groups or priority section (Unread / Starred / Important first), checkbox + shift/ctrl range select, star, importance chevron, one label chip, snippet, **hover strip** (archive / trash / read-unread / snooze), pagination 25/50/100, refresh, select-all (page), bulk archive / trash / mark-read. |
| Organizing | Archive, trash (+undo via untrash), spam, mute, star, important, move-to, label-as, snooze (3 presets + custom), unsnooze; undo toast for every single-thread action; `z` undo. |
| Labels | Create / rename / recolor / delete / add sublabel / show-in-list (show, if unread, hide) / show-in-message-list; manager modal + Settings tab; cross-account label copy (＋). |
| Search | Debounced local FTS dropdown, 3 quick chips, advanced panel (from/to/subject/words/excluded/has attachment/unread/starred/scope/date-within), local operator parser, remote paged search (≤200 threads) with "capped" notice. |
| Reader | Native HTML renderer, folder chip with ✕ (archive / remove label), label picker, per-message header with details toggle, star (thread-level), reply / reply-all / more (Open in browser, Copy text), quoted-text collapse, image blocking + "always from sender", attachment preview (image / text / PDF / audio / video) and download, inline `cid:` images, inline reply composer. |
| Compose | Floating stack + inline reply, minimize, full screen, From picker (send-as) with per-alias signature, To/Cc/Bcc chips, history + directory autocomplete with avatars, subject, **Markdown** body (bold, italic, strike, lists, quote, code, remove formatting, link, image-by-URL), 20-emoji palette, Drive link insert (read-only browse), propose meeting times (free/busy), signature insert/remove, 5 layouts + local templates, plain-text mode, labels-on-send, print draft, attach (picker, drag & drop, paste), 25 MB guard, 3 s autosave, discard, Ctrl+Enter, undo-send 5/10/20/30 s, outbox retry/discard. |
| Settings | 8 tabs: General, Labels, Inbox, Accounts, Filters & Blocked, Forwarding & POP/IMAP, Appearance, App (details §11). |
| Shortcuts | Gmail **and** Outlook schemes, per-binding rebinding with conflict detection (＋), cheat sheet (`?`). |
| OS | Windows toasts with DND, quiet hours, marketing filter, click → open thread; taskbar badge; autostart; `mailto:` handler; single instance; print via hidden WebView2. |

---

## 2. Global header

| Gmail control | What pressing it does in Gmail | App | Feasibility / note |
|---|---|---|---|
| Main menu (☰) | Collapse / expand the left nav; collapsed nav expands on hover. | ◐ | Toggles sidebar; no hover-expand. ✅ |
| Gmail logo | Go to Inbox. | ✗ | Decorative. ✅ |
| Search box | Free text + operators; autocomplete shows contacts, past searches and matching mail. | ◐ | Local matches only; **no search history / saved searches / contact suggestions**. ✅ |
| Search options (sliders) | Advanced form: From, To, Subject, Has the words, Doesn't have, **Size greater/less than**, **Date within … of [date]**, Search [scope], Has attachment, **Don't include chats**, **Create filter**, Search. | ◐ | Missing: size, date-within-of-a-date (only "last N"), "Create filter" from the form. ✅ |
| Search chips under the box | From ▾, Any time ▾, Has attachment, To ▾, Is unread, Advanced search; each opens a picker. | ◐ | 3 static chips (attachment, 7 d, from me); no pickers. ✅ |
| Search result sort | "Most relevant" / "Most recent" toggle on results. | ✗ | ✅ (remote search is relevance-ordered by Gmail; local by date). |
| AI Overview in search | Natural-language question → Gemini answer above results. | ✗ | ⛔ Google / 🛠 own AI. |
| Status indicator (Chat presence) | Active / Do not disturb / Away / Set status. | ✗ | ⛔ (no presence API); app has its own DND (＋). |
| Support (?) | Help, Training, Updates, Send feedback to Google. | ✗ | Drop or link out. |
| Settings (⚙) | Opens **Quick settings** panel (§12). | ◐ | Opens full Settings page; no quick panel. ✅ |
| Gemini (✦) | Opens the Gemini side panel (summarize, ask about inbox, draft). | ✗ | ⛔ / 🛠 own AI. |
| Google apps (⋮⋮⋮) | Launcher grid of Google apps. | ✗ | Drop (rail covers Calendar/Chat/Meet). |
| Account avatar | Manage your Google Account, switch account, Add another account, Sign out of all accounts. | ◐ | Switch, add, reconnect, mute ✓; no "Manage Google Account" link, no sign-out-all. ✅ |
| Offline-ready indicator | Cloud icon when offline is enabled. | ✗ | App is always offline-capable; a sync status indicator ("Syncing…") exists only in the list. ✅ |

## 3. Left navigation

| Gmail control | What it does | App | Feasibility / note |
|---|---|---|---|
| **Compose** | Opens a new message window. | ✓ | |
| Inbox | Inbox (with tabs / sections per inbox type); bold unread count. | ✓ | |
| Starred | `is:starred`. | ✓ | |
| Snoozed | Snoozed mail, wake time shown per row. | ✓ | Own panel with Unsnooze. |
| Important | `is:important`. | ✓ | |
| Sent | Sent mail; rows show "To: …". | ✓ | Check rows show recipient, not sender (not verified). |
| **Scheduled** | Messages waiting for schedule send; "Cancel send" turns it back into a draft. | ✗ | Follows schedule send (§8). 🛠 |
| Drafts | Drafts with count; "Discard drafts" bulk. | ◐ | Per-draft delete only; no bulk discard. ✅ |
| **Purchases** | Receipts / orders view (Gmail 2025). | ✗ | ⛔ (Google's classifier; approximate with a query). |
| **Manage subscriptions** | List of bulk senders with volume; one-click Unsubscribe per sender. | ✗ | ✅ needs `List-Unsubscribe` parsing (not stored today). |
| All Mail | Everything except Spam/Trash. | ✓ | App also has a separate **Archive** view (＋). |
| Spam | Banner "Delete all spam messages now"; 30-day auto-delete notice. | ◐ | View ✓; no "delete all" banner. ✅ |
| Trash | Banner "Empty Trash now"; 30-day notice. | ◐ | View ✓; no "Empty Trash". Needs hard delete → full `mail.google.com` scope 🔑 (`gmail.modify` cannot `delete`). |
| Categories (Social, Updates, Forums, Promotions) | Category views. | ✓ | |
| More / Less | Folds rarely used views. | ◐ | Hidden-views setting instead of a More fold. ✅ |
| Labels header **+** | Create new label dialog (name, nest under). | ✓ | Opens label manager. |
| Label row | Opens `label:x`; unread count; drop target for dragged rows. | ◐ | No drop-to-label (drag is only for cross-account copy). ✅ |
| Label ⋮ menu → Label color (palette + custom color) | Set colors. | ◐ | Palette ✓, **custom color** ✗. ✅ |
| → In label list: Show / Show if unread / Hide | | ✓ | |
| → In message list: Show / Hide | | ✓ | |
| → Edit (rename, re-parent) | Rename and change parent label. | ◐ | Rename ✓; re-parent only via rename. ✅ |
| → Remove label | Delete label. | ✓ | |
| → Add sublabel | | ✓ | |
| Nested label expand ▸ / collapse ▾ | Fold sub-labels. | ✗ | ✅ |
| Drag nav items to reorder | — (Gmail doesn't allow) | — | |
| Chat / Spaces / Meet sections in the nav (or in the left rail) | Chat DMs and spaces with unread badges, Meet "New meeting / Join". | ◐ | Embedded web panes, no native badges in the rail. ⛔ native. |
| Storage meter (footer) | "X GB of 15 GB used" → manage storage. | ✗ | ✅ (`getProfile` has no quota; Drive `about` needs `drive.metadata.readonly` ✓). |
| "Last account activity · Details" (footer) | Session list, sign-out other sessions. | ✗ | ⛔ (no API). Drop. |
| Terms · Privacy · Program policies (footer) | Links. | ✗ | Drop. |

## 4. Thread-list toolbar

| Gmail control | What it does | App | Feasibility / note |
|---|---|---|---|
| Select checkbox | Select all on page. | ✓ | Tri-state. |
| Select ▾ | All, None, Read, Unread, Starred, Unstarred. | ⌨ | All/None/Read/Unread only via `* a/n/r/u`; Starred/Unstarred missing; no dropdown. ✅ |
| "Select all N conversations in <view>" banner | Extends selection to the whole query, then bulk action runs server-side. | ✗ | ✅ (`batchModify` over paged ids). |
| Refresh ⟳ | Re-fetch. | ✓ | |
| More ⋮ (nothing selected) | **Mark all as read**. | ✗ | ✅ |
| Pagination "1–50 of 2,345" ‹ › | Page; click the range → **Newest / Oldest** ordering. | ◐ | Paging ✓ (Inbox and labels only); no oldest-first. ✅ |
| Input tools / keyboard language button | Virtual keyboards. | ✗ | Drop (OS handles IME). |

**With a selection**, Gmail swaps in:

| Button | What it does | App | Feasibility / note |
|---|---|---|---|
| Archive | Remove INBOX. | ✓ | Bulk: no undo, not offline-queued. |
| Report spam | Move to Spam, train classifier. | ✗ (bulk) | ✅ |
| Delete | Trash. | ✓ | Same bulk caveats. |
| Mark as read / unread | Toggle UNREAD. | ◐ | Bulk mark-**read** only; no bulk mark-unread. ✅ |
| Snooze | Picker (§7). | ✗ (bulk) | ✅ |
| Add to Tasks | One task per conversation. | ✗ | 🔑 `tasks`. |
| Move to ▾ | Move picker. | ✗ (bulk) | ✅ |
| Labels ▾ | Label picker with tri-state checkboxes + Create new / Manage labels. | ✗ (bulk) | ✅ |
| More ⋮ → Mark as important / not important | | ✗ (bulk) | ✅ |
| → Add star / Remove star | | ✗ (bulk) | ✅ |
| → Filter messages like these | Opens search-options pre-filled → create filter. | ✗ | ✅ |
| → Mute / Unmute | | ✗ (bulk) | ✅ |
| → Forward as attachment | New compose with the selected mails as `.eml` attachments. | ✗ | ✅ (`format=raw` fetch exists, only used for transfers). |
| Context-specific: **Not spam** (Spam), **Delete forever** (Trash/Spam), **Move to Inbox** (archived views), **Discard drafts** (Drafts), **Cancel send** (Scheduled), **Unsnooze** (Snoozed) | | ◐ | Unsnooze ✓ (per row); Move to Inbox via Move-to ✓; rest ✗. Delete forever needs 🔑 full scope (app's `Shift+Delete` is a confirmed **trash**, not a hard delete). |

## 5. Thread-list rows

| Gmail element | What it does | App | Feasibility / note |
|---|---|---|---|
| Drag handle (hover, left) | Drag rows onto a label / folder. | ◐ | Drag only to another account (＋). ✅ |
| Checkbox | Select. | ✓ | |
| Star | Toggle; with superstars, cycles star types. | ◐ | Single star; superstars ⛔ (fake with labels). |
| Importance marker | Click toggles important; tooltip explains why. | ◐ | Shown, **not clickable**. ✅ |
| Sender(s) | "me, Anna 3", bold unread names, "Draft" in red. | ◐ | Check participant list / count / draft marker rendering (not verified). ✅ |
| Label chips | All visible user labels (except the current one). | ◐ | First user label only. ✅ |
| Subject – snippet | | ✓ | No snippets-off setting. ✅ |
| Attachment chips under the row | File chips; click previews directly from the list. | ✗ | ✅ (attachment metadata is stored). |
| Calendar invite chip / RSVP in row | | ✗ | 🔑 `calendar.events`. |
| Date / time | Hover tooltip with full date. | ◐ | No full-date tooltip (not verified). ✅ |
| Hover actions: Archive, Delete, Mark read/unread, Snooze | | ✓ | |
| Right-click menu: Reply, Reply all, Forward, **Forward as attachment**, Archive, Delete, Mark read/unread, Snooze, **Add to Tasks**, Move to, Label as, Mute, **Find emails from X**, **Find emails with this subject**, **Open in new window** | | ◐ | Has Reply/All/Forward, Archive, Trash, read toggle, Important, Snooze ▸, Move ▸, Label ▸, Mute, Search from sender. Missing: forward as attachment ✅, add to tasks 🔑, find by subject ✅, open in new window ✅, report spam ✅. |
| Category tabs above the list (Primary, Promotions, Social, Updates, Forums) with new-mail preview chips | | ✗ | Categories exist only as sidebar views. ✅ |
| Promotions: deal / summary cards, "Most relevant" sort, bundled top mail | | ✗ | ⛔ (Gmail annotations are partly in MIME JSON-LD → partly ✅). |
| Package / flight summary cards | Status chips from schema.org markup. | ✗ | ✅ partially (parse JSON-LD in HTML). |
| Nudges ("Received 5 days ago. Reply?") | | ✗ | ✅ (local heuristic). |
| Inbox sections (Important & unread / Starred / Everything else) with collapse and "1–N of M" per section | | ◐ | One priority section floats; no per-section collapse/paging; no Multiple inboxes. ✅ |
| Empty states ("No new mail!", "Woohoo!") | | ✓ | |

## 6. Reader (open conversation)

### 6.1 Conversation toolbar (top)

The app has **no reader toolbar**. Actions on the open thread come only from
shortcuts, the row's right-click menu, or the folder-chip ✕.

| Gmail button | What it does | App | Feasibility / note |
|---|---|---|---|
| ← Back to <view> | Return to list (`u`). | ⌨ | Esc closes. ✅ |
| Archive | | ⌨ | `e`, chip ✕. ✅ |
| Report spam | | ⌨ | **Only `!`** — no button or menu item anywhere. ✅ |
| Delete | | ⌨ | `#`. ✅ |
| Mark as unread | | ⌨ | `Shift+U`. ✅ |
| Snooze | | ⌨ | `b` jumps straight to the "tomorrow" preset, no picker. ✅ |
| Add to Tasks | | ✗ | 🔑 `tasks`. |
| Move to | | ⌨ | `v`. ✅ |
| Labels | | ✓ | Tag button in the subject line. |
| More ⋮: Mark as not important, Add star, Filter messages like these, Mute, Create event, Switch to simple toolbar | | ◐ | Mute / important via shortcut; filter-like-these ✗ ✅; create event 🔑. |
| "3 of 2,345" ‹ › newer / older | | ⌨ | `j` / `k`. ✅ |
| Print all 🖨 | Print conversation. | ◐ | `Ctrl+P` exists **only in the Outlook scheme** → unreachable in the Gmail scheme and from any button. ✅ |
| Open in new window ↗ | Pop the conversation into its own window. | ✗ | ✅ (gpui multi-window). |
| Summarize this email (Gemini) | AI Overview card on top of the thread. | ✗ | ⛔ / 🛠 own AI. |

### 6.2 Subject line

| Gmail element | What it does | App | Note |
|---|---|---|---|
| Subject | | ✓ | |
| Importance marker | Click toggles. | ✗ | ✅ |
| Label chips with ✕ (one per label, incl. Inbox) | ✕ removes that label. | ◐ | One folder chip only (Inbox or current label). ✅ |
| Translate banner ("Translate to English" / "Always translate X") | | ✗ | 🛠 |
| Spam / phishing / unverified sender warning banners with "Looks safe" / "Report spam" | | ✗ | ◐ — Gmail puts `Authentication-Results` and spam verdict in headers; banners are buildable ✅, Gmail's danger verdict ⛔. |

### 6.3 Message header

| Gmail element | What it does | App | Feasibility / note |
|---|---|---|---|
| Avatar | Hover → contact card. | ◐ | Initials only. People photo via `avatar_get` exists for compose. ✅ |
| Sender name + `<email>` | Hover card: email, chat, video call, schedule event, "Open detailed view", **Add to contacts**. | ✗ | 🔑 `contacts` for add; rest ✅ (open Chat/Meet panes). |
| **Unsubscribe** link next to sender | `List-Unsubscribe` (mailto or RFC 8058 one-click). | ✗ | ✅ (header not stored yet). |
| "to me ▾" details popup | from, reply-to, to, cc, date, subject, **mailed-by**, **signed-by**, **security** (TLS) | ◐ | From/To/Cc only. ✅ (headers available). |
| Date ("10:32 (2 hours ago)") | | ◐ | Long date, no relative part. ✅ |
| Attachment paperclip indicator | | ✓ | |
| ☆ Star | Star this **message**. | ◐ | Stars the whole thread. ✅ (`messages.modify`). |
| 😊 Add reaction | Emoji reaction. | ✗ | ⛔ |
| ↩ Reply | | ✓ | |
| ⋮ More: Reply, Reply all, Forward, **Filter messages like this**, **Print**, **Delete this message**, **Block "X"**, **Report spam**, **Report phishing**, **Show original**, **Translate message**, **Download message**, **Mark unread from here** | | ◐ | Menu has only **Open in browser** and **Copy text** (both ＋). Missing items: filter-like ✅, print one ✅, delete one message ✅ (`messages.trash`), block ✅ (filter → trash), report spam ✅, report phishing ⛔, show original ✅, translate 🛠, download `.eml` ✅, mark unread from here ✅. |

### 6.4 Body

| Gmail element | What it does | App | Note |
|---|---|---|---|
| Rendered HTML | | ✓ | Native renderer, not a browser — fidelity varies on complex HTML. |
| "Images are not displayed" bar → Display images below / Always display from sender | | ✓ | |
| Trimmed content "•••" | Show quoted history. | ✓ | |
| Collapsed older messages ("3 older messages") / click a message header to expand or collapse it | | ✗ | Every message renders expanded; no per-message collapse, no `;` / `:`. ✅ |
| Calendar invite card: Yes / Maybe / No / More options, agenda preview | | ✗ | 🔑 `calendar.events`. |
| Dynamic email (AMP) | Interactive mail. | ✗ | ⛔ Drop. |
| Link click | Opens browser; dangerous-link interstitial. | ✓ | |

### 6.5 Attachments

| Gmail control | What it does | App | Note |
|---|---|---|---|
| Thumbnail grid with file type | | ✓ | Position top/bottom (＋). |
| Click → viewer (zoom, page nav, Print, Download, Open with, Add to Drive) | | ◐ | Preview + download ✓; no print/zoom from viewer. ✅ |
| Hover: Download | | ✓ | |
| Hover: Add to Drive / Edit with Docs / Save to Photos | | ✗ | 🔑 `drive.file`. |
| **Download all** (zip) | | ✗ | ✅ |
| **Add all to Drive** | | ✗ | 🔑 |
| "Scanned by Gmail" | | — | Informational. Drop. |

### 6.6 Bottom of the conversation

| Gmail element | What it does | App | Note |
|---|---|---|---|
| Reply / **Reply all** / Forward buttons | | ◐ | Reply + Forward pills; Reply-all only in the header icon. ✅ |
| Smart Reply chips / Suggested replies | One-tap reply text. | ✗ | ⛔ Google / 🛠 own AI. |
| Inline reply box with type ▾ (Reply, Reply all, Forward, **Edit subject**, **Pop out reply**) | | ◐ | Inline reply ✓; no type switcher / edit subject / pop-out. ✅ |
| **Send & Archive** button | | ✗ | ✅ |

## 7. Pickers

| Picker | Gmail | App | Note |
|---|---|---|---|
| Snooze | Later today, Tomorrow, **Later this week**, **This weekend**, Next week, Pick date & time. | ◐ | 3 presets + custom. ✅ |
| Move to | Type-to-filter, Inbox, labels, Spam, Trash, **Create new**, **Manage labels**. | ◐ | No create / manage from the picker. ✅ |
| Label as | Tri-state checkboxes, search, **Create new**, **Manage labels**, Apply. | ◐ | Same. ✅ |
| Create label dialog | Name + "Nest label under". | ◐ | Name + color; nest via "Add sublabel". ✅ |

## 8. Compose

### 8.1 Window

| Gmail control | What it does | App | Note |
|---|---|---|---|
| Title bar click | Minimize / restore. | ✓ | |
| ＿ Minimize | | ✓ | |
| ⤢ Full screen | | ✓ | |
| ✕ Save & close | | ✓ | |
| **Pop out** (Shift+click) | Compose in a separate window. | ✗ | ✅ |
| Multiple stacked compose windows | | ✓ | |
| "Saved" / "Saving…" status | | ✗ | ✅ |

### 8.2 Header fields

| Gmail control | What it does | App | Note |
|---|---|---|---|
| From ▾ | Send-as alias. | ✓ | Shown with ≥2 aliases. |
| To / Cc / Bcc | Chips; drag chips between fields; double-click to edit; hover card; expand **contact groups**. | ◐ | Chips ✓; drag between fields ✗, edit-in-place ✗, groups ✗ (🔑 `contacts`). |
| Autocomplete | Contacts + "Other contacts" + directory. | ✓ | History + directory. Personal Contacts 🔑. |
| "Recipients" collapsed summary | | ✓ | |
| Subject | | ✓ | |

### 8.3 Formatting bar (Aa)

The Rust composer is a **Markdown textarea**; Gmail's is a rich-text editor. This is
the biggest regression of the rewrite (the Electron build had `contentEditable`).

| Gmail control | App | Note |
|---|---|---|
| Undo / Redo | ◐ | Only the text input's own Ctrl+Z/Y. |
| Font family (Sans Serif, Serif, Fixed width, Wide, Narrow, Comic Sans, Garamond, Georgia, Tahoma, Trebuchet, Verdana) | ✗ | No Markdown form. ✅ with a rich editor. |
| Size (Small, Normal, Large, Huge) | ✗ | Same. |
| **Bold** / *Italic* | ✓ | `**` / `*`. |
| Underline | ✗ | Same. |
| Text color / background color | ✗ | Same. |
| Align left / center / right | ✗ | Same. |
| Numbered / bulleted list | ✓ | |
| Indent less / more | ✗ | Same. |
| Quote | ✓ | |
| Strikethrough | ✓ | |
| Remove formatting | ✓ | |
| Code (＋) | ＋ | Gmail has none. |

### 8.4 Bottom toolbar

| Gmail control | What it does | App | Note |
|---|---|---|---|
| **Send** | | ✓ | Through outbox. |
| Send ▾ **Schedule send**: Tomorrow morning / Tomorrow afternoon / Monday morning / Pick date & time | | ✗ | Dropdown exists with only "Send now". No API parameter → outbox hold (app must run) or relay. 🛠 |
| Formatting options (Aa) | | ✓ | |
| Attach files 📎 | | ✓ | Plus drag & drop and paste. |
| Insert link 🔗 | Text + URL dialog; email-address link. | ✓ | |
| Insert emoji 😊 | Full categorized, searchable picker. | ◐ | 20 fixed glyphs. ✅ |
| Insert files using Drive | Insert as link or attachment; **sharing check on send**. | ◐ | Link insert only; no sharing check (needs `drive` write 🔑). |
| Insert photo | Upload / URL / Photos; **inline** or as attachment. | ◐ | URL only; pasted images become attachments (no `multipart/related`). ✅ for inline CID. |
| **Toggle confidential mode** | Expiry, SMS passcode, no forward/copy/print. | ✗ | ⛔ Drop. |
| Insert signature ✒ ▾ | Choose among multiple signatures. | ◐ | One signature per alias; choose ✗. Non-primary signature **edit** ⛔. |
| **Help me write** / Proofread (Gemini) | | ✗ | ⛔ / 🛠 own AI. |
| ⋮ More options: **Default to full screen** | | ✗ | ✅ |
| → Label | | ✓ | |
| → Plain text mode | | ✓ | |
| → Print | | ✓ | |
| → **Check spelling** | | ✗ | gpui has no spell checker. 🛠 (hunspell / Windows spell API). |
| → **Templates** (insert / save draft as / overwrite / delete) | Server-side canned responses. | ◐ | Local SQLite templates + 5 layouts; not shared with Gmail web. ⛔ server-side. |
| → **Set up a time to meet** (Offer times / Create event / Help me schedule) | | ◐ | "Propose times" from free/busy ✓; create event 🔑. |
| → Layouts (Workspace branded templates) | | ◐ | 5 built-in Markdown layouts (＋-ish). |
| → **Request read receipt** (Workspace) | | ✗ | ✅ `Disposition-Notification-To` header. |
| 🗑 Discard draft | | ✓ | |
| Smart Compose (ghost-text completion) | | ✗ | ⛔ / 🛠 |
| Undo send toast "Message sent · Undo · View message" | | ◐ | Undo ✓; **View message** ✗. ✅ |
| Missing-attachment warning ("You wrote 'attached' but…") | | ✗ | ✅ |
| Large-file (>25 MB) → Drive link | | ◐ | Refused with error; Drive upload 🔑 `drive.file`. |
| Empty subject / no recipient prompts | | ◐ | Recipient required ✓; empty-subject confirm ✗. ✅ |

## 9. Search operators

| Operator | Gmail | Local (offline) | Remote |
|---|---|---|---|
| `from:` `to:` `cc:` `subject:` | ✓ | ✓ | ✓ |
| `bcc:` | ✓ (sent mail) | ✗ (not stored) | ✓ |
| `OR` / `{ }` | ✓ | ◐ bare `OR` only | ✓ |
| `-` exclude | ✓ | ✓ | ✓ |
| `AROUND n` | ✓ | ✗ | ✓ |
| `label:` `-label:` | ✓ | ✓ | ✓ |
| `category:` | ✓ | ✓ | ✓ |
| `has:attachment` | ✓ | ✓ | ✓ |
| `has:drive / document / spreadsheet / presentation / youtube` | ✓ | ✗ | ✓ |
| `has:userlabels / nouserlabels` | ✓ | ✗ | ✓ |
| `has:yellow-star` etc. (superstars) | ✓ | ✗ | ✓ |
| `list:` | ✓ | ✗ | ✓ |
| `filename:` | ✓ | ✓ | ✓ |
| `" "` exact phrase | ✓ | ◐ FTS phrase (not verified) | ✓ |
| `( )` grouping | ✓ | ✗ | ✓ |
| `in:anywhere / inbox / spam / trash / snoozed / chats` | ✓ | ◐ no `snoozed`, `chats` | ✓ |
| `is:important / starred / unread / read / muted / snoozed` | ✓ | ◐ no `snoozed` | ✓ |
| `after: before: older: newer:` | ✓ | ✓ | ✓ |
| `older_than: newer_than:` | ✓ | ✓ | ✓ |
| `deliveredto:` | ✓ | ✗ | ✓ |
| `size: larger: smaller:` | ✓ | ✗ (size not stored) | ✓ |
| `+word` exact | ✓ | ✗ | ✓ |
| `rfc822msgid:` | ✓ | ✗ | ✓ |

Local search only covers what is synced (last 90 days); older mail is reachable only by
pressing Enter (remote).

## 10. Keyboard shortcuts (Gmail's official list vs. the app's Gmail scheme)

| Keys | Gmail action | App |
|---|---|---|
| `c` | Compose | ✓ |
| `d` | Compose in a new tab | ✗ |
| `/` | Search | ✓ |
| `q` | Search chat contacts | ✗ (drop) |
| `?` | Shortcut help | ✓ (+F1) |
| `.` | Open "more actions" | ✗ |
| `,` | Focus toolbar | ✗ |
| `v` | Move to | ✓ |
| `l` | Label as | ✓ |
| `x` | Select conversation | ✓ |
| `s` | Star / rotate superstars | ✓ (single star) |
| `e` | Archive | ✓ |
| `m` | Mute | ✓ |
| `!` | Report spam | ✓ |
| `#` | Delete | ✓ |
| `r` / `Shift+R` | Reply / in new window | ✓ / ✗ |
| `a` / `Shift+A` | Reply all / in new window | ✓ / ✗ |
| `f` / `Shift+F` | Forward / in new window | ✓ / ✗ |
| `Shift+N` | Update conversation | ✗ |
| `[` / `]` | Archive and go previous / next | ✓ |
| `z` | Undo | ✓ (also undo-send) |
| `Shift+I` / `Shift+U` | Mark read / unread | ✓ |
| `_` | Mark unread from selected message | ✗ |
| `+` `=` / `-` | Important / not important | ✓ |
| `b` | Snooze (opens picker) | ◐ applies "tomorrow" directly |
| `;` / `:` | Expand / collapse entire conversation | ✗ |
| `Shift+T` | Add to Tasks | ✗ |
| `p` / `n` | Previous / next message in conversation | ✗ |
| `j` / `k` | Older / newer conversation | ✓ |
| `o` / `Enter` | Open conversation | ✗ (list has no keyboard cursor separate from open) |
| `u` | Back to list | ✗ (Esc) |
| `` ` `` / `~` | Next / previous inbox section | ✗ |
| `g i / s / b / t / d / a` | Go to Inbox / Starred / Snoozed / Sent / Drafts / All | ✓ |
| `g k` | Go to Tasks | ✗ |
| `g l` | Go to label | ✗ |
| `g n` / `g p` | Next / previous page | ✗ |
| `* a / n / r / u` | Select all / none / read / unread | ✓ |
| `* s / t` | Select starred / unstarred | ✗ |
| `Shift+Esc` / `Esc` | Focus main window / latest compose | ✗ |
| `Ctrl+.` / `Ctrl+,` | Next / previous compose window | ✗ |
| `Ctrl+Alt+,` / `Ctrl+Alt+.` | Toggle side panel | ✗ |
| **Print** | (`Ctrl+P` browser) | ✗ in Gmail scheme — add a binding |
| Compose: `Ctrl+Enter` | Send | ✓ |
| Compose: `Ctrl+Shift+C` / `Ctrl+Shift+B` / `Ctrl+Shift+F` | Add Cc / Bcc / custom From | ✗ |
| Compose: `Ctrl+K` | Insert link | ✗ |
| Compose: `Ctrl+M` | Spelling suggestions | ✗ |
| Compose: `Ctrl+B / I / U` | Bold / italic / underline | ✗ (toolbar only) |
| Compose: `Ctrl+Shift+7 / 8 / 9` | Numbered / bulleted / quote | ✗ |
| Compose: `Ctrl+[` / `Ctrl+]` | Indent less / more | ✗ |
| Compose: `Ctrl+Shift+L / E / R` | Align left / center / right | ✗ |
| Compose: `Ctrl+Shift+5 / 6`, `Ctrl+Shift+- / +` | Previous / next font, smaller / larger | ✗ |
| Compose: `Ctrl+\` | Remove formatting | ✗ |

App-only (＋): full Outlook scheme (incl. `F9` sync, `Shift+Delete`, `Ctrl+P` print),
per-binding rebinding, conflict detection, sequence bindings.

## 11. Settings, tab by tab

### General

| Gmail setting | Options | App | Feasibility |
|---|---|---|---|
| Language | Display language; input tools; RTL support | ◐ | Gmail display language ✓ (server); app UI language EN/NL ＋. |
| Phone numbers | Default country code | ✗ | ⛔ drop. |
| Maximum page size | 10–100 conversations | ✓ | 25/50/100 (Inbox tab). |
| Undo Send | 5/10/20/30 s | ✓ | |
| Default reply behavior | Reply / Reply all | ✗ | ✅ |
| Hover actions | On / off | ✗ | ✅ (hover strip always on) |
| Send and Archive | Show / hide button | ✗ | ✅ |
| Default text style | Font, size, color | ✗ | Needs rich editor. |
| Images | Always display / Ask | ✓ | |
| Dynamic email | On / off | ✗ | drop |
| Grammar / Spelling / Autocorrect | On / off | ✗ | 🛠 |
| Smart Compose / personalization | On / off | ✗ | ⛔ |
| Nudges | Suggest replies / follow-ups | ✗ | ✅ local heuristic |
| Smart Reply | On / off | ✗ | ⛔ |
| Smart features & personalization | Consent toggles | ✗ | ⛔ drop |
| Package tracking | On / off | ✗ | drop |
| Conversation View | On / off (thread vs. individual messages) | ✗ | ✅ but large (list model is thread-based). |
| Stars | Presets 1 / 4 / all; drag to order | ✗ | ⛔ (superstars). |
| Desktop notifications | New mail on / Important only / off; mail notification sound | ◐ | App-native richer version ＋ (per account, DND, quiet hours); **"important mail only"** ✗ ✅. |
| Keyboard shortcuts | On / off | ✓ | + scheme, rebinding ＋. |
| Button labels | Icons / Text | ✗ | ✅ |
| My picture | Profile photo | ✗ | ⛔ |
| Create contacts for auto-complete | Auto-add people I email | ✗ | 🔑 `contacts`; autocomplete already learns from history. |
| Importance signals for ads | | — | drop |
| Signature | Multiple named signatures; defaults for new mail / on reply-forward per alias; insert before quoted text | ◐ | One editor for the **primary** alias; per-alias signatures used but not editable (⛔ API); new vs reply defaults ✗ ✅; "before quoted text" ✗ ✅. |
| Personal level indicators | › / » markers | ✗ | ✅ |
| Snippets | Show / hide | ✗ | ✅ |
| Vacation responder | On/off, first day, last day, subject, rich message, only contacts, only my org | ◐ | All but "only people in my organization" (no `restrictToDomain`). ✅ |

### Labels

| Gmail | App |
|---|---|
| System labels show / show-if-unread / hide (Inbox, Starred, Snoozed, Important, Chats, Sent, Scheduled, Drafts, All Mail, Spam, Trash) | ◐ show/hide only (Appearance tab). ✅ |
| Categories show / hide in label list and message list | ◐ show/hide in list. |
| User labels: show in label list, show in message list, remove, edit | ✓ |

### Inbox

| Gmail setting | App | Feasibility |
|---|---|---|
| Inbox type: Default / Important first / Unread first / Starred first / **Priority Inbox** / **Multiple inboxes** | ◐ Default / Unread / Important / Starred (Appearance tab). | Priority & Multiple ✅ |
| Categories to show as tabs (Primary, Social, Promotions, Updates, Forums), include starred in Primary, Promotions bundling | ✗ | ✅ |
| Priority Inbox section config (sections, show 5/10/25, hide when empty) | ✗ | ✅ |
| Multiple inboxes (up to 5 search queries, section names, max per section, position) | ✗ | ✅ |
| Reading pane (no split / right / below) | ✓ | |
| Importance markers (show / hide, use my past actions) | ◐ always shown | ✅ toggle |
| Filtered mail (override filters / don't) | ✗ | ⛔ |

### Accounts and Import

| Gmail setting | App | Feasibility |
|---|---|---|
| Change account settings (password, recovery) | ✗ | Link out. |
| Import mail and contacts | ✗ | ⛔ drop. |
| Send mail as: list, **add another address**, edit name / reply-to, make default, "reply from the same address" vs "always default" | ◐ aliases used by compose; **no management UI** | List/default/edit ✅ with `gmail.settings.basic` for the primary; adding aliases 🔑 `gmail.settings.sharing`. |
| Check mail from other accounts (POP / Gmailify) | ✗ | ⛔ (Google is retiring Gmailify/POP fetch — [INFERENCE], verify before scoping). |
| Grant access to your account (delegation), mark-as-read-by-delegate | ✗ | 🔑 `gmail.settings.sharing` + admin. |
| Add additional storage | ✗ | Link out. |
| Account color, reorder, remove (＋) | ＋ | |

### Filters and Blocked Addresses

| Gmail | App | Feasibility |
|---|---|---|
| Criteria: From, To, Subject, Has the words, Doesn't have, Has attachment | ✓ | |
| Criteria: **Size greater / less than**, **Don't include chats** | ✗ | ✅ |
| Actions: Skip Inbox, Mark as read, Star, Apply label, Never spam, Delete | ✓ | |
| Actions: **Forward to**, **Always / Never mark important**, **Categorize as** | ✗ | Important & category ✅; forward ✅ (verified address only; `FilterActions` type lacks the field). |
| "Also apply filter to matching conversations" | ✗ | ✅ (search + `batchModify`). |
| **Edit** filter | ✗ | ✅ (API has no update: delete + recreate). |
| Export / Import filters (XML) | ✗ | ✅ |
| Create filter from search / from a message ("Filter messages like this") | ✗ | ✅ |
| Blocked addresses: list, unblock | ✓ | Block also from reader menu ✗ ✅. |

### Forwarding and POP/IMAP

| Gmail | App | Feasibility |
|---|---|---|
| Add a forwarding address (+ verification code) | ✗ (status read-only) | 🔑 `gmail.settings.sharing` |
| Forward a copy to X and keep / mark read / archive / delete | ✗ | 🔑 same |
| POP: enable for all mail / from now on / disable | ◐ toggle (always "from now on") | ✅ |
| POP: when accessed keep / mark read / archive / delete | ✗ | ✅ |
| IMAP: enable / disable | ✓ | |
| IMAP: auto-expunge, deleted-message behavior, folder size limits | ✗ | ✅ |

### Add-ons, Chat and Meet, Advanced, Offline, Themes

| Gmail | App | Note |
|---|---|---|
| Add-ons (Workspace Marketplace) | ✗ | ⛔ drop. |
| Chat: on / off, position left / right; Meet: show in main menu | ◐ | Rail toggles panes; no per-pane hide. ✅ |
| Advanced: Auto-advance (newer / older / back to list) | ✗ | ✅ |
| Advanced: Custom keyboard shortcuts | ＋ | Richer. |
| Advanced: Templates | ◐ | Local only (§8). |
| Advanced: Unread message icon (tab favicon) | ＋ | Taskbar badge. |
| Offline: enable, sync last 7 / 30 / 90 days, download attachments, keep data on sign-out | ◐ | Always offline; window fixed at 90 days; no attachment pre-download, no setting. ✅ |
| Themes: images, dark, colors, text background, vignette, blur | ◐ | Light/Dark/System + 4 accents + UI scale ＋. Images drop. |

## 12. Quick settings panel (gear)

| Gmail | App |
|---|---|
| Apps in Gmail → Customize (Chat & Meet) | ✗ |
| Density: Default / Comfortable / Compact (with attachment chips difference) | ◐ Comfortable / Compact only, in Settings → Appearance. |
| Theme: View all | ✓ (Appearance) |
| Inbox type (with preview) | ✓ (Appearance) |
| Reading pane: none / right / below | ✓ (Appearance) |
| Email threading (conversation view) | ✗ |
| See all settings | — |

The panel itself (slide-out, instant apply) does not exist. ✅

## 13. Side panels, AI and adjacent surfaces

| Gmail | App | Feasibility |
|---|---|---|
| Calendar side panel (day view, create event, drag mail → event) | ◐ full Calendar web pane in the rail; no side panel | 🔑 `calendar.events` for native. |
| Keep side panel | ✗ | ⛔ (Keep API Enterprise-only). |
| Tasks side panel, "Add to Tasks", `g k` | ✗ | 🔑 `tasks`. |
| Contacts side panel, create / edit contact, groups | ✗ | 🔑 `contacts`. |
| Chat / Spaces / Meet | ◐ web panes (＋: Meet rooms bounce to the browser) | ⛔ native. |
| Gemini: AI Inbox (to-dos + topics), conversation summaries, Help me write, Proofread, Suggested replies, Help me schedule, AI Overview search, Gmail Live (voice, mobile) | ✗ | ⛔ Google; 🛠 own AI (Gmail MCP server went GA 2026-11-24; needs a separate *agentic* OAuth client). |
| Desktop notifications | ＋ | Per account, DND, quiet hours, marketing filter, sounds. **Polling only** (45 s): no push. |
| Mail search for Chat messages (`in:chats`) | ✗ | ⛔ drop. |

---

## 14. Rewrite regressions and doc corrections

Real regressions versus the Electron build:

| Item | Detail |
|---|---|
| Rich-text compose | Underline, font family, size, color, alignment, indent are gone (`compose/mod.rs` says so). |
| Spell check | Dropped: gpui has no spell checker. |
| Push notifications | `GMAIL-PARITY.md` lists "push via a self-hosted relay" as ahead of Gmail; in the Rust tree `GmailClient::watch` / `stop_watch` have no caller. Sync is 45 s polling. |
| Print reachability | Print is bound only in the Outlook scheme (`Ctrl+P`). Gmail-scheme users have no way to print. |
| Report spam reachability | Only the `!` shortcut; no button or menu item. |

`GMAIL-PARITY.md` uses ✅ to mean *buildable*, not *done*. Show original, Unsubscribe,
Mark unread from here, Select-all-matching, and Save-all are **not** in the app — and
were not in the Electron build either. Everything that doc marks as **Done** is still
present in Rust, except the push relay above.

Dead code found:

| Field | Note |
|---|---|
| `Settings.pane_right` | No control, no reader; replaced by `pane_layout`. |
| `Settings.signature` (global) | Nothing writes it; only a last-resort fallback for databases migrated from Electron. |

Known limitations (not bugs): Bcc is lost on drafts reopened from the server (Gmail strips
it); inline `cid:` images are matched by filename, not Content-ID; bulk actions are not
undoable and not offline-queued.

## 15. Largest gaps, grouped by cost

**No new scope (✅)**: reader toolbar (incl. visible Spam / Print buttons) · per-message ⋮ menu
(show original, download `.eml`, print one, delete one, block, mark unread from here,
filter like this) · Unsubscribe + Manage subscriptions · category tabs, Priority
Inbox, Multiple inboxes · select-all-matching + full bulk toolbar (spam, snooze, move,
label, star, important, mute, unread) with undo · Send & Archive · read receipts · inline
pasted images · filter edit / forward / size / apply-to-existing / import-export · General
tab backlog (reply default, hover toggle, snippets, auto-advance, button labels, personal
indicators) · Quick settings panel · missing shortcuts (§10) · empty Trash/Spam banners
(needs full `mail.google.com` scope for true delete 🔑) · search history, size/date pickers,
contact suggestions · configurable sync window · pop-out windows (compose, conversation).

**New scopes (one reconnect if batched, 🔑)**: `drive.file` (save to Drive, >25 MB as
Drive link) · `calendar.events` (RSVP, create event) · `tasks` · `contacts` (add contact,
groups, hover card) · `gmail.settings.sharing` (aliases, forwarding, delegation) ·
`https://mail.google.com/` (Delete forever, Empty Trash).

**Services (🛠)**: schedule send + Scheduled view · push relay · spell check · translate ·
AI (summaries, suggested replies, help me write).

**Recommend dropping (⛔)**: confidential mode, emoji reactions, superstars (or fake with
labels), report phishing, server-side templates, POP import / Gmailify, add-ons, dynamic
email, themes with images, account-activity footer, Keep, Smart Compose.
