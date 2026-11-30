# Attachment position in the reader — design

**Date:** 2026-07-30

## Problem

In the thread reader, a message's attachment chips render *below* the message body
(`ThreadReader.tsx`, after `<MessageBody>`). On long messages the attachments —
often the reason the mail was sent — are off screen until you scroll to the end.
The user wants them at the top by default, and wants the placement to be a
setting rather than a hardcoded change.

## Design

### Setting

Add to `Settings` in `src/shared/settings.ts`:

```ts
export type AttachmentsPosition = 'top' | 'bottom'
```

- Field: `attachmentsPosition: AttachmentsPosition`
- Default: `'top'` — this deliberately changes the current behaviour for existing
  users. Every other inbox-customization default preserves the old look; this one
  does not, because "attachments on top" is the requested new normal.
- Persistence needs no work: `src/main/store/settings.ts` merges any row whose
  key exists in `DEFAULT_SETTINGS`, so a new key round-trips for free.

Pure helper, tested like the other mapping helpers in `settings.ts`:

```ts
export function attachmentsAbove(position: AttachmentsPosition): boolean
```

### Reader

`'top'` places the chip block between the sender header and the message text,
per message — each message keeps its own attachments. `'bottom'` keeps today's
placement (after the body, before the Reply/Forward buttons).

```
top                             bottom
┌──────────────────────────┐    ┌──────────────────────────┐
│ (avatar) Sender   <date> │    │ (avatar) Sender   <date> │
│ to me ▾                  │    │ to me ▾                  │
│ 2 attachments            │    │ Hi Luca, invoice ...     │
│ [📄 invoice.pdf] [📄 ..] │    │ 2 attachments            │
│ Hi Luca, invoice ...     │    │ [📄 invoice.pdf] [📄 ..] │
│ ( Reply ) ( Forward )    │    │ ( Reply ) ( Forward )    │
└──────────────────────────┘    └──────────────────────────┘
```

The chip list JSX (~45 lines) is extracted from `MessageView` into a local
`AttachmentList` component so it can be rendered on either side of
`<MessageBody>` without duplication. `MessageView` and `ThreadReader` take an
`attachmentsPosition` prop, threaded from `App.tsx` exactly as `autoLoadImages`
already is. Spacing: the top variant uses a bottom margin instead of the
bottom variant's `mt-6`, so neither placement doubles up whitespace.

### Settings UI

The placement is a look-and-layout choice, so it lives where the other ones do:
the **Appearance** tab ("Weergave"), in the layout section right after "Reading
width", and in the **quick settings** drawer that fronts the most-used
appearance choices. Both use the same `PreviewRadioGroup` as reading pane and
reader width, with a new `AttachmentsPositionPreview` thumbnail in
`LayoutControls.tsx` — accent chips leading or trailing the body bars — so the
two options are recognizable at a glance rather than read as words.

It is deliberately *not* also on the Inbox tab: that tab keeps page size,
image loading and notifications. Duplicating one setting across two tabs
invites the two controls to drift apart.

The i18n keys stay `inbox.attachmentsPosition.*`, matching the neighbouring
`inbox.readingPane.*` / `inbox.readerWidth.*` keys that already render on the
Appearance tab.

New i18n keys in both `en.ts` and `nl.ts`:
`inbox.attachmentsPosition.title` / `.desc` / `.top` / `.bottom`.

## Testing

No DOM test harness exists in this repo (vitest, no `@testing-library/react`),
so coverage is at the seams the repo does test:

- `attachmentsAbove()` maps both values (new cases in `inbox-customization.test.ts`).
- `DEFAULT_SETTINGS.attachmentsPosition === 'top'`.
- `settings-store.test.ts` already asserts a full `DEFAULT_SETTINGS` round-trip,
  which now covers the new key; add an explicit save/read of `'bottom'`.

Reader ordering itself is verified by the manual native smoke.

## Out of scope

- Attachment placement in the composer.
- A thread-level "all attachments in this conversation" strip (considered and
  rejected: it detaches attachments from the message that carried them).
- Per-account overrides — this is a global setting like the rest of the tab.
