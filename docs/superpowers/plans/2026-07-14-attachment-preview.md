# Attachment Preview Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement the approved spec `docs/superpowers/specs/2026-07-14-attachment-preview-design.md`: clicking an attachment chip in the thread reader opens a full-screen preview overlay (image / PDF / text / audio / video, Gmail-style), a hover download icon on each chip keeps today's direct-download path, non-previewable types get a file-type card with a prominent Download button, and attachments over 20 MB require an explicit Preview click before fetching.

**Architecture:** Two new pure helpers (`previewKind`, `formatSize`) decide the renderer and format sizes, both fully unit-tested; a new `AttachmentPreview` overlay component owns the fetch state machine (idle → loading → error/ready), the blob-URL lifecycle, and a capture-phase Escape handler copied from the LabelsMenu pattern. Data flows through the existing `api.getAttachment` base64 IPC channel unchanged; fetched bytes are kept in component state so the overlay's Download button never refetches. One small main-process change relaxes the `will-frame-navigate` subframe guard to allow our own `blob:` URLs (and the Chromium PDF extension frame) so the PDF `<iframe>` can render.

**Tech Stack:** Electron 42.6.1 + React + TypeScript (electron-vite), Tailwind utility classes with the app's CSS variables, vitest (node environment) for pure-function tests, project i18n via `src/renderer/src/i18n` (en + nl).

## Global Constraints

- TDD for all pure logic: write the failing test first, watch it fail, then implement.
- Commit style: type-only Conventional Commits (`feat:`, `fix:`, `test:`, …), imperative mood, summary under 72 chars, NO Co-authored-by trailer.
- Every user-facing string (including tooltips and aria-labels) is an i18n key in BOTH `src/renderer/src/i18n/en.ts` and `nl.ts`, per `.claude/skills/localizing-ui-strings/SKILL.md` — natural informal-"je" Dutch, keys placed under matching section comments in both files.
- Tests are vitest in node environment — pure functions only, no DOM/jsdom; overlay DOM behavior is verified manually per the spec (Task 5).
- `npm run typecheck` and `npm test` must pass at every commit.
- Text previews must NEVER use `dangerouslySetInnerHTML` — text renders as a React text node inside `<pre>`.
- Blob URLs must be revoked when the overlay closes or the previewed attachment changes (effect cleanup).

---

### Task 1: Pure `previewKind` helper

Maps an attachment's MIME type + filename to a preview renderer kind, with extension fallback for the generic `application/octet-stream` (and empty) MIME types Gmail sometimes reports. MIME is authoritative when it is specific — a mislabeled `.pdf` under a random MIME type stays non-previewable.

**Files:**
- Create: `/home/developer/projects/gmail-native/src/renderer/src/lib/previewKind.ts`
- Test: `/home/developer/projects/gmail-native/tests/preview-kind.test.ts`

**Interfaces:**
- Consumes: nothing (pure, no i18n needed — returns a discriminant, not display text).
- Produces:
  ```ts
  export type PreviewKind = 'image' | 'pdf' | 'text' | 'audio' | 'video'
  export function previewKind(mimeType: string, filename: string): PreviewKind | null
  ```

**Steps:**

- [ ] Write the failing table-driven test at `/home/developer/projects/gmail-native/tests/preview-kind.test.ts`:

  ```ts
  import { expect, test } from 'vitest'
  import { previewKind, type PreviewKind } from '../src/renderer/src/lib/previewKind'

  const cases: [string, string, string, PreviewKind | null][] = [
    // [name, mimeType, filename, expected]
    ['png by mime', 'image/png', 'photo.png', 'image'],
    ['jpeg by mime', 'image/jpeg', 'scan.jpeg', 'image'],
    ['svg counts as image (safe in <img>: scripts never run)', 'image/svg+xml', 'logo.svg', 'image'],
    ['pdf by mime', 'application/pdf', 'report.pdf', 'pdf'],
    ['plain text', 'text/plain', 'notes.txt', 'text'],
    ['html previews as source text, never rendered', 'text/html', 'page.html', 'text'],
    ['csv is text', 'text/csv', 'rows.csv', 'text'],
    ['json is text', 'application/json', 'data.json', 'text'],
    ['xml is text', 'application/xml', 'feed.xml', 'text'],
    ['audio by mime', 'audio/mpeg', 'song.mp3', 'audio'],
    ['audio ogg', 'audio/ogg', 'clip.ogg', 'audio'],
    ['video by mime', 'video/mp4', 'clip.mp4', 'video'],
    ['video webm', 'video/webm', 'demo.webm', 'video'],
    ['mime parameters are stripped', 'text/csv; charset=utf-8', 'rows.csv', 'text'],
    ['mime matching is case-insensitive', 'IMAGE/PNG', 'photo.png', 'image'],
    // --- octet-stream extension fallback ---
    ['octet-stream + .pdf', 'application/octet-stream', 'report.pdf', 'pdf'],
    ['octet-stream + uppercase image ext', 'application/octet-stream', 'scan.JPG', 'image'],
    ['octet-stream + .png', 'application/octet-stream', 'shot.png', 'image'],
    ['octet-stream + .csv', 'application/octet-stream', 'rows.csv', 'text'],
    ['octet-stream + .log', 'application/octet-stream', 'app.log', 'text'],
    ['octet-stream + .md', 'application/octet-stream', 'readme.md', 'text'],
    ['octet-stream + .xml', 'application/octet-stream', 'feed.xml', 'text'],
    ['octet-stream + .txt', 'application/octet-stream', 'notes.txt', 'text'],
    ['octet-stream + .json', 'application/octet-stream', 'data.json', 'text'],
    ['octet-stream + .m4a', 'application/octet-stream', 'voicemail.m4a', 'audio'],
    ['octet-stream + .mp4', 'application/octet-stream', 'video.mp4', 'video'],
    ['octet-stream + unknown ext', 'application/octet-stream', 'archive.zip', null],
    ['octet-stream + no extension', 'application/octet-stream', 'README', null],
    ['octet-stream + trailing dot', 'application/octet-stream', 'weird.', null],
    ['empty mime falls back to extension', '', 'notes.md', 'text'],
    // --- non-previewable ---
    ['docx has no preview', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'letter.docx', null],
    ['xlsx has no preview', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'sheet.xlsx', null],
    ['zip has no preview', 'application/zip', 'bundle.zip', null],
    ['specific unknown mime wins over previewable extension', 'application/vnd.something', 'file.pdf', null],
  ]

  test.each(cases)('%s', (_name, mimeType, filename, expected) => {
    expect(previewKind(mimeType, filename)).toBe(expected)
  })
  ```

- [ ] Run `npm test -- tests/preview-kind.test.ts` — expect failure: module resolution error (`Cannot find module '../src/renderer/src/lib/previewKind'` / failed to load), because the helper does not exist yet.
- [ ] Create `/home/developer/projects/gmail-native/src/renderer/src/lib/previewKind.ts`:

  ```ts
  // Decides which renderer the attachment preview overlay uses for a given
  // attachment, or null for the no-preview file card. MIME is authoritative
  // when specific; the generic application/octet-stream (or an empty MIME)
  // that Gmail sometimes reports falls back to the filename extension.
  export type PreviewKind = 'image' | 'pdf' | 'text' | 'audio' | 'video'

  const TEXT_MIMES = new Set(['application/json', 'application/xml'])

  const EXT_KINDS: Record<string, PreviewKind> = {
    png: 'image',
    jpg: 'image',
    jpeg: 'image',
    gif: 'image',
    webp: 'image',
    bmp: 'image',
    svg: 'image',
    pdf: 'pdf',
    txt: 'text',
    csv: 'text',
    log: 'text',
    md: 'text',
    xml: 'text',
    json: 'text',
    mp3: 'audio',
    wav: 'audio',
    ogg: 'audio',
    m4a: 'audio',
    mp4: 'video',
    webm: 'video',
  }

  export function previewKind(mimeType: string, filename: string): PreviewKind | null {
    const mime = mimeType.trim().toLowerCase().split(';')[0].trim()
    if (mime.startsWith('image/')) return 'image'
    if (mime.startsWith('audio/')) return 'audio'
    if (mime.startsWith('video/')) return 'video'
    if (mime.startsWith('text/')) return 'text'
    if (mime === 'application/pdf') return 'pdf'
    if (TEXT_MIMES.has(mime)) return 'text'
    if (mime === '' || mime === 'application/octet-stream') {
      const dot = filename.lastIndexOf('.')
      if (dot === -1 || dot === filename.length - 1) return null
      return EXT_KINDS[filename.slice(dot + 1).toLowerCase()] ?? null
    }
    return null
  }
  ```

- [ ] Run `npm test -- tests/preview-kind.test.ts` — expect all cases green.
- [ ] Run `npm run typecheck` and `npm test` (full suite) — expect both green.
- [ ] Commit:

  ```bash
  git add src/renderer/src/lib/previewKind.ts tests/preview-kind.test.ts
  git commit -m "feat: add previewKind helper for attachment previews"
  ```

---

### Task 2: Pure `formatSize` helper + all preview i18n keys (en + nl)

There is NO existing byte formatter in the codebase — the only size display today is the inline `t('reader.kb', { size: Math.round(a.sizeBytes / 1024) })` in ThreadReader (checked `src/renderer/src/lib/` and `src/shared/`; nothing to reuse). This task adds a human-size formatter that threads `t: TFunction` per the localizing-ui-strings skill, plus every i18n key the overlay and the reworked chips need, in one commit. (`reader.kb` stays for now; Task 4 removes it when its last usage is replaced.)

**Files:**
- Create: `/home/developer/projects/gmail-native/src/renderer/src/lib/formatSize.ts`
- Modify: `/home/developer/projects/gmail-native/src/renderer/src/i18n/en.ts`
- Modify: `/home/developer/projects/gmail-native/src/renderer/src/i18n/nl.ts`
- Test: `/home/developer/projects/gmail-native/tests/format-size.test.ts`

**Interfaces:**
- Consumes: `import type { TFunction } from '../i18n'` — `type TFunction = (key: string, vars?: Record<string, string | number>) => string` (already exported by `src/renderer/src/i18n/index.ts`).
- Produces:
  ```ts
  export function formatSize(bytes: number, t: TFunction): string
  ```

**Steps:**

- [ ] Write the failing test at `/home/developer/projects/gmail-native/tests/format-size.test.ts` (same pattern as `tests/attachment-label.test.ts`: import the real `t`, which defaults to the `en` locale, and assert exact English strings):

  ```ts
  import { expect, test } from 'vitest'
  import { t } from '../src/renderer/src/i18n'
  import { formatSize } from '../src/renderer/src/lib/formatSize'

  const cases: [number, string][] = [
    [0, '0 B'],
    [500, '500 B'],
    [1023, '1023 B'],
    [1024, '1 KB'],
    [1536, '1.5 KB'],
    [345_678, '337.6 KB'],
    [1_048_576, '1 MB'],
    [4_404_019, '4.2 MB'],
    [20 * 1024 * 1024, '20 MB'],
    [1_073_741_824, '1 GB'],
    [1_664_299_828, '1.6 GB'],
  ]

  test.each(cases)('formatSize(%i) -> %s', (bytes, expected) => {
    expect(formatSize(bytes, t)).toBe(expected)
  })
  ```

- [ ] Run `npm test -- tests/format-size.test.ts` — expect failure: module resolution error for `formatSize.ts` (does not exist yet).
- [ ] Create `/home/developer/projects/gmail-native/src/renderer/src/lib/formatSize.ts`:

  ```ts
  import type { TFunction } from '../i18n'

  const KB = 1024
  const MB = KB * 1024
  const GB = MB * 1024

  function round1(n: number): number {
    return Math.round(n * 10) / 10
  }

  // Human-readable attachment size ("337.6 KB", "4.2 MB"). `t` is threaded in
  // so the unit sentence is localized (tests pass the en translator). At most
  // one decimal; whole numbers render without a trailing ".0".
  export function formatSize(bytes: number, t: TFunction): string {
    if (bytes < KB) return t('size.b', { size: bytes })
    if (bytes < MB) return t('size.kb', { size: round1(bytes / KB) })
    if (bytes < GB) return t('size.mb', { size: round1(bytes / MB) })
    return t('size.gb', { size: round1(bytes / GB) })
  }
  ```

- [ ] Add the keys to `/home/developer/projects/gmail-native/src/renderer/src/i18n/en.ts`. First, inside the existing `// --- thread reader ---` block, directly after the line `'reader.attachmentMany': '{count} attachments',` add:

  ```ts
  'reader.preview': 'Preview {filename}',
  ```

  Then, immediately after the closing of the thread-reader block (before `// --- composer ---`), add two new sections:

  ```ts
  // --- file sizes (lib/formatSize, threaded via t) ---
  'size.b': '{size} B',
  'size.kb': '{size} KB',
  'size.mb': '{size} MB',
  'size.gb': '{size} GB',

  // --- attachment preview overlay ---
  'preview.title': '{filename} ({size})',
  'preview.download': 'Download',
  'preview.close': 'Close',
  'preview.loading': 'Loading {filename}…',
  'preview.error': "Couldn't load the attachment.",
  'preview.retry': 'Retry',
  'preview.none': 'No preview available for this file type',
  'preview.tooLarge': "This file is large ({size}), so it isn't loaded automatically.",
  'preview.previewAnyway': 'Preview',
  'preview.truncated': 'Preview truncated to the first 1 MB — download the file to see everything.',
  ```

- [ ] Add the same keys at the same positions in `/home/developer/projects/gmail-native/src/renderer/src/i18n/nl.ts` (nl is typed `Record<keyof typeof en, string>`, so typecheck fails until this is done — never paper over with English values). Inside the thread-reader block, after `'reader.attachmentMany': '{count} bijlagen',` add:

  ```ts
  'reader.preview': 'Voorbeeld van {filename} bekijken',
  ```

  Then the two new sections (note: Dutch uses lowercase `kB`, matching the existing `'reader.kb': '{size} kB'` entry):

  ```ts
  // --- file sizes (lib/formatSize, threaded via t) ---
  'size.b': '{size} B',
  'size.kb': '{size} kB',
  'size.mb': '{size} MB',
  'size.gb': '{size} GB',

  // --- attachment preview overlay ---
  'preview.title': '{filename} ({size})',
  'preview.download': 'Downloaden',
  'preview.close': 'Sluiten',
  'preview.loading': '{filename} laden…',
  'preview.error': 'Kan de bijlage niet laden.',
  'preview.retry': 'Opnieuw proberen',
  'preview.none': 'Geen voorbeeld beschikbaar voor dit bestandstype',
  'preview.tooLarge': 'Dit bestand is groot ({size}) en wordt daarom niet automatisch geladen.',
  'preview.previewAnyway': 'Voorbeeld bekijken',
  'preview.truncated': 'Voorbeeld ingekort tot de eerste 1 MB — download het bestand om alles te zien.',
  ```

- [ ] Run `npm test -- tests/format-size.test.ts` — expect all cases green (the English `size.*` keys resolve; note the assertion `'20 MB'` proves whole numbers get no trailing `.0`).
- [ ] Run `npm run typecheck` and `npm test` — expect both green (typecheck proves en/nl key parity).
- [ ] Commit:

  ```bash
  git add src/renderer/src/lib/formatSize.ts tests/format-size.test.ts src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts
  git commit -m "feat: add formatSize helper and attachment preview strings"
  ```

---

### Task 3: `AttachmentPreview` overlay component + download lib + main-process frame guard

The overlay component with the full state machine, per-kind renderers, blob-URL lifecycle, capture-phase Escape close, and a Download button that reuses fetched bytes. Also extracts the existing download logic into a shared lib (ThreadReader keeps its own copy until Task 4 rewires it), and relaxes the main-process subframe-navigation guard so the PDF `<iframe>` can load `blob:` URLs.

**PDF viewer availability (verified for this repo):** the BrowserWindow `webPreferences` at `src/main/index.ts:46-50` set only `preload`, `contextIsolation: true`, `nodeIntegration: false` — there is no `plugins: false`. In Electron 42.6.1 (this project's exact version), the built-in Chromium PDF viewer is created *unconditionally* — `RendererClientBase::OverrideCreatePlugin` in `shell/renderer/renderer_client_base.cc` (tag v42.6.1) instantiates the internal PDF plugin for `pdf::kInternalPluginMimeType` *before* it ever consults the `enable_plugins` webPreference, and `ElectronBrowserClient::OverrideWebPreferences` sets `prefs->plugins_enabled = true` unconditionally. So the PDF viewer IS available with the current webPreferences; no `plugins: true` change and no runtime `previewKind` degradation to `null` is needed. The one real obstacle is the app's own `will-frame-navigate` guard (`src/main/index.ts:56-58`), which cancels ALL subframe navigations — including our preview iframe's `blob:` load and the PDF extension's internal frame — hence the guard change below. Task 5 confirms rendering in the running app.

**Files:**
- Create: `/home/developer/projects/gmail-native/src/renderer/src/lib/download.ts`
- Create: `/home/developer/projects/gmail-native/src/renderer/src/components/AttachmentPreview.tsx`
- Modify: `/home/developer/projects/gmail-native/src/main/index.ts` (will-frame-navigate guard)
- Test: none (DOM-bound — vitest runs in node env; behavior is verified manually in Task 5). The pure logic it consumes (`previewKind`, `formatSize`) is already covered by Tasks 1–2.

**Interfaces:**
- Consumes:
  ```ts
  // src/renderer/src/lib/previewKind.ts (Task 1)
  export function previewKind(mimeType: string, filename: string): PreviewKind | null
  // src/renderer/src/lib/formatSize.ts (Task 2)
  export function formatSize(bytes: number, t: TFunction): string
  // src/renderer/src/api.ts (existing, unchanged)
  api.getAttachment(accountId: number, messageId: string, attachmentId: string): Promise<string> // base64
  // src/shared/types.ts (existing)
  interface AttachmentMeta { filename: string; mimeType: string; sizeBytes: number; attachmentId: string }
  ```
- Produces:
  ```ts
  // src/renderer/src/lib/download.ts
  export function saveBlob(blob: Blob, filename: string): void
  export async function downloadAttachment(accountId: number, messageId: string, att: AttachmentMeta): Promise<void>
  // src/renderer/src/components/AttachmentPreview.tsx
  export function AttachmentPreview(props: {
    accountId: number
    messageId: string
    attachment: AttachmentMeta
    onClose: () => void
  }): ReactElement
  ```

**Steps:**

- [ ] Create `/home/developer/projects/gmail-native/src/renderer/src/lib/download.ts` (logic lifted verbatim from the `downloadAttachment` helper currently at the top of `ThreadReader.tsx`, split so the overlay can save already-fetched bytes without a second IPC fetch):

  ```ts
  import type { AttachmentMeta } from '../../../shared/types'
  import { api } from '../api'

  // Trigger a save-to-disk for a blob via a temporary anchor. Revocation is
  // deferred: revoking synchronously can race the browser's download handoff
  // for the just-clicked link, especially in Electron/Chromium where the
  // download start is scheduled rather than immediate.
  export function saveBlob(blob: Blob, filename: string): void {
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = filename
    a.click()
    setTimeout(() => URL.revokeObjectURL(url), 10_000)
  }

  // Fetch-then-save: base64 over IPC -> Blob with the attachment's real MIME
  // type -> anchor download. Used by the chip hover icon and by the overlay
  // when it hasn't fetched the bytes yet (no-preview card / >20 MB guard).
  export async function downloadAttachment(accountId: number, messageId: string, att: AttachmentMeta): Promise<void> {
    const base64 = await api.getAttachment(accountId, messageId, att.attachmentId)
    const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0))
    saveBlob(new Blob([bytes], { type: att.mimeType || 'application/octet-stream' }), att.filename)
  }
  ```

- [ ] Create `/home/developer/projects/gmail-native/src/renderer/src/components/AttachmentPreview.tsx`:

  ```tsx
  import { useEffect, useMemo, useState, type ReactNode } from 'react'
  import type { AttachmentMeta } from '../../../shared/types'
  import { api } from '../api'
  import { useT } from '../i18n'
  import { downloadAttachment, saveBlob } from '../lib/download'
  import { formatSize } from '../lib/formatSize'
  import { previewKind } from '../lib/previewKind'
  import { Close } from './icons'

  // Above this size the overlay does not auto-fetch (base64 over IPC is
  // expensive); the user gets an explicit Preview button instead.
  const SIZE_GUARD_BYTES = 20 * 1024 * 1024
  // Text previews render at most this many bytes, with a truncation note.
  const TEXT_PREVIEW_BYTES = 1024 * 1024

  type FetchState =
    | { phase: 'idle' }
    | { phase: 'loading' }
    | { phase: 'error' }
    | { phase: 'ready'; bytes: Uint8Array }

  export function AttachmentPreview({
    accountId,
    messageId,
    attachment,
    onClose,
  }: {
    accountId: number
    messageId: string
    attachment: AttachmentMeta
    onClose: () => void
  }) {
    const t = useT()
    const kind = previewKind(attachment.mimeType, attachment.filename)
    const [state, setState] = useState<FetchState>({ phase: 'idle' })
    const [blobUrl, setBlobUrl] = useState<string | null>(null)
    // wanted: previewable files under the size guard fetch immediately; large
    // ones wait for the explicit Preview click. attempt: bumped by Retry.
    const [wanted, setWanted] = useState(kind !== null && attachment.sizeBytes <= SIZE_GUARD_BYTES)
    const [attempt, setAttempt] = useState(0)

    useEffect(() => {
      if (!wanted) return
      let cancelled = false
      setState({ phase: 'loading' })
      api.getAttachment(accountId, messageId, attachment.attachmentId).then(
        (base64) => {
          if (cancelled) return
          setState({ phase: 'ready', bytes: Uint8Array.from(atob(base64), (c) => c.charCodeAt(0)) })
        },
        () => {
          if (!cancelled) setState({ phase: 'error' })
        },
      )
      return () => {
        cancelled = true
      }
    }, [wanted, attempt, accountId, messageId, attachment.attachmentId])

    // Blob URL lifecycle: created when bytes arrive, revoked by the effect
    // cleanup when the overlay unmounts (close) or the attachment changes.
    // A file previewed by extension fallback may carry application/octet-stream;
    // the PDF iframe strictly needs application/pdf, so derive it from `kind`.
    useEffect(() => {
      if (state.phase !== 'ready' || kind === null) return
      const type = kind === 'pdf' ? 'application/pdf' : attachment.mimeType || 'application/octet-stream'
      const url = URL.createObjectURL(new Blob([state.bytes], { type }))
      setBlobUrl(url)
      return () => {
        URL.revokeObjectURL(url)
        setBlobUrl(null)
      }
    }, [state, kind, attachment.mimeType])

    // Capture phase + stopPropagation (LabelsMenu pattern): while the overlay
    // is open it owns Escape exclusively, so App's bubble-phase shortcut
    // router never sees the keystroke and can't also close the open thread.
    useEffect(() => {
      const onKeyDown = (e: KeyboardEvent) => {
        if (e.key !== 'Escape') return
        e.stopPropagation()
        onClose()
      }
      document.addEventListener('keydown', onKeyDown, { capture: true })
      return () => document.removeEventListener('keydown', onKeyDown, { capture: true })
    }, [onClose])

    // Preview-then-download costs one fetch: reuse the bytes when we have them.
    const download = () => {
      if (state.phase === 'ready') {
        saveBlob(
          new Blob([state.bytes], { type: attachment.mimeType || 'application/octet-stream' }),
          attachment.filename,
        )
      } else {
        void downloadAttachment(accountId, messageId, attachment)
      }
    }

    const text = useMemo(() => {
      if (kind !== 'text' || state.phase !== 'ready') return null
      const truncated = state.bytes.length > TEXT_PREVIEW_BYTES
      const slice = truncated ? state.bytes.subarray(0, TEXT_PREVIEW_BYTES) : state.bytes
      return { value: new TextDecoder('utf-8').decode(slice), truncated }
    }, [kind, state])

    const size = formatSize(attachment.sizeBytes, t)

    const fileCard = (message: string, withPreviewButton: boolean) => (
      <div className="flex max-w-md flex-col items-center gap-3 rounded-2xl bg-[var(--surface)] px-10 py-8 text-center">
        <span className="flex size-14 items-center justify-center rounded-xl bg-[#e8f0fe] text-[#0b57d0]">
          <svg width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
            <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
            <polyline points="14 2 14 8 20 8" />
          </svg>
        </span>
        <div className="max-w-full truncate text-[14px] text-[var(--text-1)]">{attachment.filename}</div>
        <div className="text-[12px] text-[var(--text-3)]">{size}</div>
        <div className="text-[13px] text-[var(--text-2)]">{message}</div>
        <div className="mt-2 flex gap-3">
          {withPreviewButton && (
            <button
              type="button"
              onClick={() => setWanted(true)}
              className="rounded-[18px] border border-[var(--hairline-strong)] px-[22px] py-[9px] text-[14px] text-[var(--text-1)] hover:bg-[var(--accent-soft)]"
            >
              {t('preview.previewAnyway')}
            </button>
          )}
          <button
            type="button"
            onClick={download}
            className="rounded-[18px] bg-[var(--accent)] px-[22px] py-[9px] text-[14px] text-white hover:opacity-90"
          >
            {t('preview.download')}
          </button>
        </div>
      </div>
    )

    let body: ReactNode
    if (state.phase === 'ready' && kind === 'text' && text !== null) {
      body = (
        <div className="flex h-full w-full max-w-4xl flex-col gap-2">
          {text.truncated && <div className="text-center text-[12px] text-white/80">{t('preview.truncated')}</div>}
          <pre className="min-h-0 flex-1 overflow-auto rounded-lg bg-white p-4 font-mono text-[12px] leading-relaxed whitespace-pre-wrap text-[#202124]">
            {text.value}
          </pre>
        </div>
      )
    } else if (state.phase === 'ready' && kind !== null && blobUrl !== null) {
      if (kind === 'image') {
        body = <img src={blobUrl} alt={attachment.filename} className="max-h-full max-w-full object-contain" />
      } else if (kind === 'pdf') {
        // Deliberately NOT sandboxed: Chromium refuses to render PDFs in
        // sandboxed frames (it downloads instead), and the framed content is a
        // same-origin blob we minted with type application/pdf — the only
        // execution surface is Chromium's own PDF viewer.
        body = <iframe src={blobUrl} title={attachment.filename} className="h-full w-full rounded-lg border-0 bg-white" />
      } else if (kind === 'audio') {
        body = <audio controls src={blobUrl} className="w-full max-w-xl" />
      } else {
        body = <video controls src={blobUrl} className="max-h-full max-w-full" />
      }
    } else if (state.phase === 'loading' || (state.phase === 'ready' && kind !== null)) {
      // Second arm covers the one-render gap between bytes arriving and the
      // blob-URL effect committing.
      body = (
        <div className="flex flex-col items-center gap-3 text-white/90">
          <div className="size-8 animate-spin rounded-full border-2 border-white/30 border-t-white" />
          <div className="text-[13px]">{t('preview.loading', { filename: attachment.filename })}</div>
        </div>
      )
    } else if (state.phase === 'error') {
      body = (
        <div className="flex flex-col items-center gap-3 text-white/90">
          <div className="text-[13px]">{t('preview.error')}</div>
          <button
            type="button"
            onClick={() => setAttempt((a) => a + 1)}
            className="rounded-[18px] border border-white/40 px-[22px] py-[9px] text-[14px] hover:bg-white/10"
          >
            {t('preview.retry')}
          </button>
        </div>
      )
    } else if (kind === null) {
      body = fileCard(t('preview.none'), false)
    } else {
      // idle + previewable + over the size guard
      body = fileCard(t('preview.tooLarge', { size }), true)
    }

    return (
      <div
        className="fixed inset-0 z-50 flex flex-col bg-black/80"
        role="dialog"
        aria-modal="true"
        aria-label={t('preview.title', { filename: attachment.filename, size })}
      >
        <div className="flex shrink-0 items-center gap-3 px-4 py-3 text-white">
          <div className="min-w-0 flex-1 truncate text-[14px]">
            {t('preview.title', { filename: attachment.filename, size })}
          </div>
          <button
            type="button"
            onClick={download}
            className="rounded-full border border-white/40 px-4 py-1.5 text-[13px] hover:bg-white/10"
          >
            {t('preview.download')}
          </button>
          <button
            type="button"
            onClick={onClose}
            aria-label={t('preview.close')}
            className="flex size-9 items-center justify-center rounded-full hover:bg-white/10"
          >
            <Close size={18} />
          </button>
        </div>
        <div className="flex min-h-0 flex-1 items-center justify-center p-6">{body}</div>
      </div>
    )
  }
  ```

- [ ] Modify the `will-frame-navigate` handler in `/home/developer/projects/gmail-native/src/main/index.ts` (currently lines 56-58). Replace:

  ```ts
  win.webContents.on('will-frame-navigate', (event) => {
    if (event.frame !== win.webContents.mainFrame) event.preventDefault()
  })
  ```

  with:

  ```ts
  win.webContents.on('will-frame-navigate', (event) => {
    if (event.frame === win.webContents.mainFrame) return
    // Subframes may navigate only to our own blob: URLs (attachment previews)
    // and the Chromium PDF viewer extension's internal frame. Mail content
    // can't mint blob URLs — the message iframe never runs script — so any
    // blob: navigation originates from the app's own renderer code.
    if (event.url.startsWith('blob:') || event.url.startsWith('chrome-extension://mhjfbmdgcfjbbpaeojofohoefgiehjai/')) return
    event.preventDefault()
  })
  ```

  (`mhjfbmdgcfjbbpaeojofohoefgiehjai` is Chromium's fixed built-in PDF viewer extension ID; without this allowance the guard cancels the PDF viewer's own inner-frame load. Task 5 verifies this in the running app.)

- [ ] Run `npm run typecheck` and `npm test` — expect both green (no new tests; existing suite must not regress).
- [ ] Commit:

  ```bash
  git add src/renderer/src/lib/download.ts src/renderer/src/components/AttachmentPreview.tsx src/main/index.ts
  git commit -m "feat: add attachment preview overlay component"
  ```

---

### Task 4: Wire the overlay into ThreadReader's attachment chips

Chip click now opens the preview overlay; a download icon that appears on hover keeps today's direct-download path. The old chip click=download behavior is removed, the local `downloadAttachment` helper is replaced by the Task 3 lib, and the chip's size line switches from the ad-hoc `reader.kb` key to `formatSize` (retiring `reader.kb` from both locale files).

**Files:**
- Modify: `/home/developer/projects/gmail-native/src/renderer/src/components/ThreadReader.tsx`
- Modify: `/home/developer/projects/gmail-native/src/renderer/src/i18n/en.ts` (remove `reader.kb`)
- Modify: `/home/developer/projects/gmail-native/src/renderer/src/i18n/nl.ts` (remove `reader.kb`)
- Test: none (DOM wiring; verified manually in Task 5). Full suite still runs — `tests/attachment-label.test.ts` and friends must stay green.

**Interfaces:**
- Consumes (from Tasks 2–3):
  ```ts
  // src/renderer/src/components/AttachmentPreview.tsx
  function AttachmentPreview(props: { accountId: number; messageId: string; attachment: AttachmentMeta; onClose: () => void }): ReactElement
  // src/renderer/src/lib/download.ts
  async function downloadAttachment(accountId: number, messageId: string, att: AttachmentMeta): Promise<void>
  // src/renderer/src/lib/formatSize.ts
  function formatSize(bytes: number, t: TFunction): string
  // i18n keys: 'reader.preview' ("Preview {filename}"), 'reader.download' ("Download {filename}", pre-existing)
  ```
- Produces: no new exports — `ThreadReader` behavior change only.

**Steps:**

- [ ] In `/home/developer/projects/gmail-native/src/renderer/src/components/ThreadReader.tsx`, delete the module-level `downloadAttachment` function (currently lines 17-30, including its comment) and update the imports at the top of the file. Remove `AttachmentMeta` from the type-only import ONLY if it becomes unused (it won't — the new state uses it; keep it). Add:

  ```ts
  import { AttachmentPreview } from './AttachmentPreview'
  import { downloadAttachment } from '../lib/download'
  import { formatSize } from '../lib/formatSize'
  ```

  With the local helper gone, check whether `api` is still imported/used in this file — it is (`api.isImageAllowed` / `api.allowImages` in `MessageView`), so the `import { api } from '../api'` line stays.

- [ ] In `MessageView`, add overlay state next to the existing `imagesAllowed`/`detailsOpen` state:

  ```ts
  const [preview, setPreview] = useState<AttachmentMeta | null>(null)
  ```

- [ ] Replace the attachment chip markup inside `MessageView` (the current `msg.attachments.map((a) => (<button ... onClick={() => void downloadAttachment(...)} ...>))` block, currently lines 291-309) with a click-to-preview chip plus a hover download icon. Note the outer element stays a `<button>` for the preview action, and the download control is a sibling absolutely positioned over the chip's right edge (nesting a button inside a button is invalid HTML):

  ```tsx
  {msg.attachments.map((a) => (
    <div key={a.attachmentId} className="group relative">
      <button
        type="button"
        onClick={() => setPreview(a)}
        title={t('reader.preview', { filename: a.filename })}
        className="flex min-w-[200px] items-center gap-3 rounded-xl border border-[var(--hairline-strong)] bg-[var(--surface)] py-3 pr-12 pl-3.5 text-left hover:shadow-sm"
      >
        <span className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-[#e8f0fe] text-[#0b57d0]">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
            <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
            <polyline points="14 2 14 8 20 8" />
          </svg>
        </span>
        <span className="min-w-0">
          <div className="truncate text-[13px] text-[var(--text-1)]">{a.filename}</div>
          <div className="text-[11px] text-[var(--text-3)]">{formatSize(a.sizeBytes, t)}</div>
        </span>
      </button>
      <button
        type="button"
        onClick={() => void downloadAttachment(accountId, msg.id, a)}
        title={t('reader.download', { filename: a.filename })}
        className="absolute top-1/2 right-2.5 flex size-8 -translate-y-1/2 items-center justify-center rounded-full bg-[var(--surface)] text-[var(--text-2)] opacity-0 group-hover:opacity-100 hover:bg-[var(--hover)] focus-visible:opacity-100"
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
          <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
          <polyline points="7 10 12 15 17 10" />
          <line x1="12" y1="15" x2="12" y2="3" />
        </svg>
      </button>
    </div>
  ))}
  ```

- [ ] Render the overlay at the end of `MessageView`'s JSX, as the last child of the root `<div className="border-b ...">` (after the reply/forward buttons `<div className="mt-7 flex gap-3">...</div>`). The `key` forces a clean remount — fresh fetch state and blob lifecycle — if a different attachment is previewed:

  ```tsx
  {preview && (
    <AttachmentPreview
      key={preview.attachmentId}
      accountId={accountId}
      messageId={msg.id}
      attachment={preview}
      onClose={() => setPreview(null)}
    />
  )}
  ```

- [ ] Remove the now-unused `'reader.kb'` key from BOTH locale files: delete the line `'reader.kb': '{size} KB',` from `/home/developer/projects/gmail-native/src/renderer/src/i18n/en.ts` and `'reader.kb': '{size} kB',` from `/home/developer/projects/gmail-native/src/renderer/src/i18n/nl.ts`. Then confirm nothing else references it:

  ```bash
  grep -rn "reader.kb" /home/developer/projects/gmail-native/src /home/developer/projects/gmail-native/tests
  ```

  Expected: no matches. (nl is `Record<keyof typeof en, string>`, so removing it from `en.ts` but not `nl.ts` fails typecheck — remove from both.)

- [ ] Run `npm run typecheck` and `npm test` — expect both green.
- [ ] Commit:

  ```bash
  git add src/renderer/src/components/ThreadReader.tsx src/renderer/src/i18n/en.ts src/renderer/src/i18n/nl.ts
  git commit -m "feat: open attachment previews from reader chips"
  ```

---

### Task 5: Manual verification in the running app

Overlay behavior is DOM-bound and excluded from vitest (node env) by design — this task verifies it end to end in the running app, per the spec's testing section. No commit is produced unless fixes are needed (fix commits use `fix:` prefix and must keep typecheck + tests green).

**Files:**
- Modify: none expected (fixes only if a check fails).
- Test: manual checklist below.

**Interfaces:**
- Consumes: the running app (`npm run dev` — the `predev` hook rebuilds better-sqlite3 automatically) with a connected Gmail account. Send yourself test mails containing: a JPG/PNG image, a PDF, a `.txt` file, a `.docx`, and a >20 MB video or zip (Gmail's own limit is 25 MB, so a ~22 MB file works).
- Produces: a verified feature; any regressions found are fixed before the branch is finished.

**Steps:**

- [ ] Start the app with `npm run dev` and open a thread with the image attachment. Click the chip: overlay opens with a dimmed backdrop, header shows `filename (size)` per `preview.title`, the image renders contained (no cropping/overflow). Click the header Download button: file saves, and the devtools Network/console shows NO second `attachment:get` fetch (bytes reused).
- [ ] Press Escape with the overlay open: the overlay closes and the thread STAYS open (capture-phase handler owns the keystroke — App's shortcut router must not also act on the same press). Press Escape again: now the thread closes as before.
- [ ] PDF: click the PDF chip. Confirm Chromium's PDF viewer renders inside the overlay iframe (toolbar, scrollable pages). This confirms the Task 3 finding that Electron 42.6.1 creates the internal PDF plugin unconditionally (no `plugins` webPreference needed) AND that the relaxed `will-frame-navigate` guard admits the blob + PDF-extension frame loads — watch the main-process terminal and devtools console for cancelled-navigation noise. If the viewer does NOT render (blank frame / download prompt), the spec's fallback applies: degrade `previewKind`'s `'pdf'` mapping to `null` (no-preview card) and record why.
- [ ] Text: click the `.txt` chip — content appears in a scrollable monospace `<pre>`, correctly for the app's locale strings. Also verify with an HTML attachment if available: it must show SOURCE text, never rendered HTML. If a >1 MB text file is available, confirm the `preview.truncated` note appears.
- [ ] No-preview: click the `.docx` chip — file-type card with icon, filename, size, the `preview.none` line, and a prominent Download button that downloads the file.
- [ ] Size guard: click the >20 MB attachment's chip — NO auto-fetch (no spinner, no `attachment:get` in the network/IPC log); card shows the `preview.tooLarge` notice with Preview and Download buttons. Click Preview: fetch runs, then either renders (video) or behaves per its kind. Click Download from the card (fresh overlay): direct download works.
- [ ] Hover path: hover an attachment chip — the download icon fades in on the right; clicking it downloads immediately WITHOUT opening the overlay, and the chip's click target still opens the overlay.
- [ ] Error/Retry: with devtools open, simulate a failure (toggle offline in devtools Network panel or temporarily kill connectivity) and click a chip: the localized `preview.error` line and Retry button appear; restore connectivity, click Retry: the preview loads.
- [ ] Blob lifecycle: open and close several previews, then open devtools console and confirm no accumulating errors; re-opening the same attachment re-fetches and renders correctly (URL was revoked on close, new one minted on open).
- [ ] Locale: switch the app language to Dutch in settings and re-check the overlay (title, Downloaden, Sluiten, `Geen voorbeeld beschikbaar voor dit bestandstype`, tooltips `Voorbeeld van {filename} bekijken` / `{filename} downloaden`) — every string renders in Dutch, sizes show `kB`.
- [ ] Run the final gates: `npm run typecheck` and `npm test` — both green. If any fix commits were made, re-run the affected checklist items.
