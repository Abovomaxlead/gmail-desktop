# Label color UX cleanup (Brok A)

Date: 2026-07-17
Status: approved

## Context

Two label-color surfaces read poorly:

1. **Context menu picker** (`labelMenu.ts` + `ContextMenu.tsx`): each color row shows
   the raw hex string (`#fb4c2f`) as its text instead of the color itself.
2. **Label manager rows** (`LabelManager.tsx`): every label row renders a full inline
   row of 8 color swatches, making the list very busy once there are many labels.

Gmail's API only accepts colors from a fixed palette (`GMAIL_LABEL_COLORS`, 8 entries in
`src/shared/labelColors.ts`) — arbitrary hex is rejected on sync. Decision: keep the
existing 8 colors; do **not** add custom/free colors or expand the palette. Broader inbox
customization is a separate spec (Brok B).

## Scope

Renderer-only. No backend, IPC, sync, or palette changes.

### 1. Context menu color picker

- Each color row shows a colored **swatch + a localized color name** (Rood, Oranje, Geel,
  Groen, Mint, Blauw, Paars, Roze / Red, Orange, Yellow, Green, Mint, Blue, Purple, Pink).
- The selected color keeps a check indicator (right side); the "geen" (none) row stays on top.
- Implementation: add an optional `swatch?: string` field to the check-variant of the
  `MenuItem` model (`contextMenu.ts`); render it in the leading slot in `ContextMenu.tsx`.
  Other menus are unaffected (field is optional).
- Color names come from `t()` via a shared helper keyed by bg hex, added to `nl.ts` + `en.ts`.

### 2. Label manager rows

- Replace the per-row inline swatch strip with a single **color button** (shows the label's
  current color). Clicking it opens a small **popover** with the 8 swatches + "geen".
- Row layout becomes calm: `[color dot] Name  ⟶  [color button] [rename] [delete]`.
- New shared component **`LabelColorPicker`** (popover: swatches + none), reused both in the
  per-label row and in the "New label" create form so both are consistent.
- `rename` (prompt) and `delete` (confirm) are left unchanged — out of scope.

## Out of scope (Brok B, separate spec)

Custom/free colors, palette expansion, and all inbox-layout customization (message list,
reading pane/panels, theme/appearance, sidebar/labels).

## Testing

- Unit: `LabelColorPicker` — selecting a swatch calls `onSetColor` with the correct bg/text
  pair; "geen" clears the color.
- Unit/render: context menu color rows render swatch + name (not raw hex).
- Native smoke by the user afterward.
