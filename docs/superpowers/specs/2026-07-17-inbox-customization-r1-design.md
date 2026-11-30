# Inbox customization — round 1 (Brok B)

Date: 2026-07-17
Status: approved (scope), spec under review

## Context

The user wants the end user to be able to customize the inbox layout a LOT. This is
"Brok B", split from the earlier label-color work (Brok A, PR #17). Round 1 is
deliberately **broad & simple**: many new settings that reuse the existing settings
infrastructure (a `Row` control in a settings tab + automatic persistence via
`settings:set`). No drag-to-resize or drag-to-reorder — those are round 2.

All settings are global (not per-account), added to `Settings` / `DEFAULT_SETTINGS` in
`src/shared/settings.ts`, rendered as a `Row` in `AppearanceTab.tsx` or `InboxPanel.tsx`,
consumed where the relevant UI renders, and persisted automatically by
`changeSettings()` in `App.tsx` (no store change needed — the SQLite key/value store
tolerates new keys).

## Scope — 7 settings

### Theme & appearance (AppearanceTab)

1. **UI scale** — `uiScale: 90 | 100 | 110 | 125` (percent), default `100`.
   Applied as CSS `zoom` on the `#root` shell (`root.style.zoom = String(uiScale/100)`),
   mirroring how `applyAccent` sets a root property in `App.tsx`. `zoom` scales layout
   coordinates uniformly, so fixed-position menus (rendered inside `#root`) stay
   consistent. Control: a pill group like the density control.

### Reading pane & panels (InboxPanel)

2. **Reading pane position** — `paneLayout: 'right' | 'bottom' | 'off'`, default `'right'`.
   Replaces the boolean `paneRight` control on the Inbox tab.
   - `'right'` — current side-by-side grid (`gridTemplateColumns`).
   - `'off'` — full-width list; a thread opens as a full page with a Back button
     (this is exactly today's `paneRight === false` branch in `App.tsx`).
   - `'bottom'` — NEW layout branch: list on top, reader below, via
     `gridTemplateRows` (fixed ratio, e.g. `minmax(0,1fr) minmax(220px,45%)`). No drag.
   Back-compat: existing users with no `paneLayout` default to `'right'`. The `paneRight`
   field stays in the type for now (unused by layout) to avoid a data migration.

3. **List column width** — `listWidth: 'narrow' | 'normal' | 'wide'`, default `'normal'`.
   Maps to the first grid track in `App.tsx` (currently `minmax(340px,420px)`):
   narrow `minmax(300px,340px)`, normal `minmax(340px,420px)`, wide `minmax(420px,520px)`.
   Applies to the `'right'` layout (and the list pane of `'bottom'` where relevant).

4. **Sidebar width** — `sidebarWidth: 'narrow' | 'normal' | 'wide'`, default `'normal'`.
   Replaces the hardcoded `w-64` (256px) with an inline width:
   narrow 208px, normal 256px, wide 304px. Collapsed state (width 0) is unchanged.
   Consumed at the sidebar wrapper in `App.tsx` and the Sidebar root.

5. **Reader reading width** — `readerWidth: 'comfortable' | 'full'`, default `'full'`
   (preserves current behavior). `'comfortable'` caps the reader's message content at a
   readable measure (~720px, centered) at the reader content container in
   `ThreadReader.tsx`; `'full'` = current uncapped width.

### Sidebar & labels (InboxPanel)

6. **Show/hide system folders** — `hiddenSystemViews: string[]`, default `[]`.
   Sidebar filters `SYSTEM_VIEWS` by excluding hidden keys before rendering. Keys reuse
   the existing `SYSTEM_VIEWS` entries and their `titleKey` labels: `inbox`, `starred`,
   `snoozed`, `sent`, `drafts`, `archive`, `allmail`, `spam`, `trash`, plus the category
   views. Control: a checkbox list in InboxPanel (one row per view, checked = visible).
   All views are hideable (max user freedom).

7. **Sidebar list density** — `sidebarDensity: 'comfortable' | 'compact'`, default
   `'comfortable'`. Tighter row padding/height in the sidebar (system views + label rows)
   when `'compact'`. Consumed in the Sidebar row styling.

## Out of scope (round 2 / dropped)

- Round 2 (interactive): drag-to-resize panes with persisted geometry, drag-to-reorder
  sidebar items and labels, UI corner-radius theming (needs a token refactor).
- Dropped this round: custom accent color, font-family choice, compact reader header,
  and all message-list row knobs (avatars, preview lines, date format, unread style).

## Pure helpers (for testability)

Add small pure mapping helpers next to `densityPadding` in `shared/settings.ts`, each
unit-tested in `tests/`:

- `listColumnsTemplate(listWidth): string` → the `gridTemplateColumns` first track.
- `sidebarWidthPx(sidebarWidth): number` → 208 | 256 | 304.
- `readerMaxWidth(readerWidth): string | undefined` → `'720px'` | `undefined`.
- `uiZoom(uiScale): number` → `uiScale / 100`.
- `visibleSystemViews(allKeys, hidden): string[]` → filter helper for the sidebar
  (pure; keeps the ordering of `SYSTEM_VIEWS`).

The React consumption points (grid branches, zoom effect, checkbox list, sidebar density)
are verified via typecheck + build + native smoke, consistent with the repo's existing
approach (no React render-test infra).

## i18n

New keys in both `nl.ts` and `en.ts` under an `appearance.*` / `inbox.*` section for each
control's title/description and the option labels (UI scale %, pane positions, width
sizes, reader width, sidebar density). System-folder checkbox labels reuse existing
`folder.*` keys.

## Refinement (post-review)

Per user feedback the controls were consolidated and dressed up:

- **All layout controls live on the Appearance ("Weergave") tab**, grouped under three
  section headings: *Interface* (UI scale, theme, accent), *List & panels* (list density,
  reading pane, list/sidebar width, reader width, sidebar density), *Sidebar folders*.
  Nothing layout-related stays on the Inbox tab (it keeps page size, auto-load images,
  notifications).
- **Gmail-style previews**: each layout option is a radio row with a small schematic
  preview thumbnail (`LayoutControls.tsx`: `PreviewRadioGroup` + per-setting preview
  components `PanePreview`/`ListWidthPreview`/`SidebarWidthPreview`/`ReaderWidthPreview`/
  `DensityPreview`). UI scale uses a `Segmented` pill control (a magnitude, no preview).
- **System-folders control** redesigned from the cramped wrapped checkbox row into a tidy
  2-column checkbox list inside a bordered well, left-aligned.

## Testing

- Unit tests for each pure helper above.
- Full suite green, typecheck + build green.
- Native smoke by the user (WSLg white-screen ⇒ run on Windows-native).
