/**
 * Layout-picker primitives for the Appearance tab: a Gmail-style radio group
 * where each option carries a small schematic preview thumbnail, a segmented
 * control for magnitude choices (UI scale), and the per-setting preview
 * thumbnails themselves. Presentation only — state lives in the caller.
 */

import type { CSSProperties, ReactNode } from 'react'
import type { AttachmentsPosition, PaneLayout, PanelWidth, ReaderWidth, Density, InboxType } from '../../../../shared/settings'

// --- generic controls -------------------------------------------------------

export interface PreviewOption<T extends string | number> {
  value: T
  label: string
  sub?: string
  preview: ReactNode
}

export function PreviewRadioGroup<T extends string | number>({
  ariaLabel,
  value,
  options,
  onChange,
}: {
  ariaLabel: string
  value: T
  options: PreviewOption<T>[]
  onChange: (v: T) => void
}) {
  return (
    <div role="radiogroup" aria-label={ariaLabel} style={{ display: 'flex', flexDirection: 'column', gap: 6, flex: 'none', minWidth: 300 }}>
      {options.map((o) => {
        const checked = o.value === value
        return (
          <button
            key={String(o.value)}
            type="button"
            role="radio"
            aria-checked={checked}
            onClick={() => onChange(o.value)}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 12,
              width: '100%',
              padding: '8px 10px',
              borderRadius: 10,
              border: `1px solid ${checked ? 'color-mix(in srgb, var(--accent) 40%, transparent)' : 'transparent'}`,
              background: checked ? 'var(--accent-soft)' : 'transparent',
              cursor: 'pointer',
              textAlign: 'left',
              font: 'inherit',
              color: 'var(--text-1)',
            }}
          >
            <span
              style={{
                width: 16,
                height: 16,
                borderRadius: '50%',
                border: `2px solid ${checked ? 'var(--accent)' : 'var(--hairline-strong)'}`,
                flex: 'none',
                position: 'relative',
              }}
            >
              {checked && (
                <span style={{ position: 'absolute', inset: 2, borderRadius: '50%', background: 'var(--accent)' }} />
              )}
            </span>
            <span style={{ flex: 1, fontSize: 13.5 }}>
              {o.label}
              {o.sub && <span style={{ color: 'var(--text-3)', fontSize: 12, marginLeft: 6 }}>{o.sub}</span>}
            </span>
            {o.preview}
          </button>
        )
      })}
    </div>
  )
}

export function Segmented<T extends string | number>({
  ariaLabel,
  value,
  options,
  onChange,
}: {
  ariaLabel: string
  value: T
  options: { value: T; label: string }[]
  onChange: (v: T) => void
}) {
  return (
    <div
      role="group"
      aria-label={ariaLabel}
      style={{ display: 'inline-flex', flex: 'none', border: '1px solid var(--hairline-strong)', borderRadius: 999, overflow: 'hidden' }}
    >
      {options.map((o, i) => {
        const active = o.value === value
        return (
          <button
            key={String(o.value)}
            type="button"
            aria-pressed={active}
            onClick={() => onChange(o.value)}
            style={{
              font: 'inherit',
              fontSize: 13,
              padding: '7px 16px',
              border: 'none',
              borderLeft: i === 0 ? 'none' : '1px solid var(--hairline)',
              background: active ? 'var(--accent-soft)' : 'var(--surface)',
              color: active ? 'var(--accent)' : 'var(--text-1)',
              fontWeight: active ? 600 : 400,
              cursor: 'pointer',
            }}
          >
            {o.label}
          </button>
        )
      })}
    </div>
  )
}

// --- preview thumbnails -----------------------------------------------------

const THUMB: CSSProperties = {
  width: 74,
  height: 50,
  flex: 'none',
  borderRadius: 6,
  border: '1px solid var(--hairline-strong)',
  background: 'var(--surface-raised)',
  overflow: 'hidden',
  display: 'flex',
  padding: 4,
  gap: 3,
}
const PANEL: CSSProperties = { background: 'var(--surface)', borderRadius: 3, padding: 3, display: 'flex', flexDirection: 'column', gap: 3 }
const BAR = (w: string | number = '100%'): CSSProperties => ({
  height: 4,
  width: w,
  borderRadius: 2,
  background: 'color-mix(in srgb, var(--text-2) 45%, transparent)',
  flex: 'none',
})
const ACCENT_BLOCK: CSSProperties = { background: 'color-mix(in srgb, var(--accent) 55%, transparent)', borderRadius: 3, flex: 'none' }

export function PanePreview({ layout }: { layout: PaneLayout }) {
  if (layout === 'bottom') {
    return (
      <span style={{ ...THUMB, flexDirection: 'column' }}>
        <span style={{ ...PANEL, flex: 'none', height: 18 }}>
          <span style={BAR()} />
          <span style={BAR('80%')} />
        </span>
        <span style={{ ...PANEL, flex: 1 }}>
          <span style={BAR('60%')} />
          <span style={BAR()} />
        </span>
      </span>
    )
  }
  if (layout === 'off') {
    return (
      <span style={THUMB}>
        <span style={{ ...PANEL, flex: 1 }}>
          <span style={BAR()} />
          <span style={BAR('90%')} />
          <span style={BAR()} />
          <span style={BAR('75%')} />
        </span>
      </span>
    )
  }
  return (
    <span style={THUMB}>
      <span style={{ ...PANEL, flex: 'none', width: 24 }}>
        <span style={BAR()} />
        <span style={BAR()} />
        <span style={BAR('80%')} />
      </span>
      <span style={{ ...PANEL, flex: 1 }}>
        <span style={BAR('70%')} />
        <span style={BAR()} />
        <span style={BAR('85%')} />
      </span>
    </span>
  )
}

export function ListWidthPreview({ width }: { width: PanelWidth }) {
  const w = width === 'narrow' ? 16 : width === 'wide' ? 36 : 26
  return (
    <span style={THUMB}>
      <span style={{ ...PANEL, flex: 'none', width: w }}>
        <span style={BAR()} />
        <span style={BAR('80%')} />
      </span>
      <span style={{ ...PANEL, flex: 1 }}>
        <span style={BAR('70%')} />
        <span style={BAR()} />
      </span>
    </span>
  )
}

export function SidebarWidthPreview({ width }: { width: PanelWidth }) {
  const w = width === 'narrow' ? 10 : width === 'wide' ? 24 : 16
  return (
    <span style={THUMB}>
      <span style={{ ...ACCENT_BLOCK, width: w }} />
      <span style={{ ...PANEL, flex: 1 }}>
        <span style={BAR('70%')} />
        <span style={BAR()} />
      </span>
    </span>
  )
}

export function ReaderWidthPreview({ mode }: { mode: ReaderWidth }) {
  const comfortable = mode === 'comfortable'
  return (
    <span style={THUMB}>
      <span style={{ ...PANEL, flex: 1, alignItems: comfortable ? 'center' : 'stretch' }}>
        <span style={BAR(comfortable ? '55%' : '100%')} />
        <span style={BAR(comfortable ? '55%' : '100%')} />
        <span style={BAR(comfortable ? '45%' : '85%')} />
      </span>
    </span>
  )
}

// Attachment chips (accent blocks) leading or trailing the message body.
export function AttachmentsPositionPreview({ position }: { position: AttachmentsPosition }) {
  const chips = (
    <span style={{ display: 'flex', gap: 3, flex: 'none' }}>
      <span style={{ ...ACCENT_BLOCK, width: 15, height: 7 }} />
      <span style={{ ...ACCENT_BLOCK, width: 11, height: 7 }} />
    </span>
  )
  const body = (
    <>
      <span style={BAR()} />
      <span style={BAR('85%')} />
      <span style={BAR('70%')} />
    </>
  )
  return (
    <span style={THUMB}>
      <span style={{ ...PANEL, flex: 1 }}>
        {position === 'top' ? (
          <>
            {chips}
            {body}
          </>
        ) : (
          <>
            {body}
            {chips}
          </>
        )}
      </span>
    </span>
  )
}

export function InboxTypePreview({ type }: { type: InboxType }) {
  const marker = type === 'unread' ? '✉' : type === 'starred' ? '★' : type === 'important' ? '›' : null
  return (
    <span style={THUMB}>
      <span style={{ ...PANEL, flex: 1 }}>
        <span style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
          <span style={BAR('55%')} />
          {marker && (
            <span style={{ marginLeft: 'auto', fontSize: 9, lineHeight: 1, color: 'color-mix(in srgb, var(--accent) 80%, transparent)' }}>
              {marker}
            </span>
          )}
        </span>
        <span style={BAR()} />
        <span style={BAR('80%')} />
      </span>
    </span>
  )
}

export function DensityPreview({ mode }: { mode: Density }) {
  const compact = mode === 'compact'
  return (
    <span style={THUMB}>
      <span style={{ ...PANEL, flex: 1, gap: compact ? 2 : 4, justifyContent: 'center' }}>
        <span style={BAR('80%')} />
        <span style={BAR('65%')} />
        <span style={BAR('75%')} />
        {compact && <span style={BAR('60%')} />}
      </span>
    </span>
  )
}
