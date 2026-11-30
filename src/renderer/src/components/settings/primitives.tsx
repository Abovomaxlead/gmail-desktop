/**
 * Shared UI primitives for the Settings screen — Row, Toggle,
 * SectionHeading, AccountAvatar, and common style helpers — so every
 * settings tab shares the same design grammar and dark-mode tokens.
 */

import type { CSSProperties, ReactNode } from 'react'
import { type AccentName } from '../../../../shared/settings'

// Shared settings design grammar — extracted so every tab component draws from
// the same primitives (Row / Toggle / SectionHeading / control styles). All
// colors are semantic tokens; dark-mode-correct from birth.

export const ACCENT_ORDER: { name: AccentName; labelKey: string }[] = [
  { name: 'blue', labelKey: 'accent.blue' },
  { name: 'red', labelKey: 'accent.red' },
  { name: 'green', labelKey: 'accent.green' },
  { name: 'purple', labelKey: 'accent.purple' },
]

// 6-swatch row for per-account avatar color (Task 7): the four accent
// colors plus yellow/teal, per the reference screenshot.
export const ACCOUNT_SWATCHES: string[] = ['#0b57d0', '#d93025', '#188038', '#f9ab00', '#8430ce', '#12a4af']

export function nameFromEmail(email: string): string {
  return email.split('@')[0] ?? email
}

export function Row({
  title,
  description,
  control,
  stack,
}: {
  title: string
  description: string
  control: ReactNode
  stack?: boolean
}) {
  return (
    <div
      style={{
        display: 'flex',
        flexDirection: stack ? 'column' : 'row',
        alignItems: stack ? 'stretch' : 'center',
        justifyContent: 'space-between',
        gap: stack ? 10 : 24,
        padding: '18px 0',
        borderTop: '1px solid var(--hairline)',
      }}
    >
      <div>
        <div style={{ fontSize: 14, color: 'var(--text-1)' }}>{title}</div>
        <div style={{ fontSize: 13, color: 'var(--text-2)', marginTop: 2 }}>{description}</div>
      </div>
      {control}
    </div>
  )
}

export function Toggle({ on, onToggle, label }: { on: boolean; onToggle: () => void; label: string }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      onClick={onToggle}
      style={{
        flex: 'none',
        position: 'relative',
        width: 40,
        height: 22,
        borderRadius: 11,
        border: 'none',
        cursor: 'pointer',
        background: on ? 'var(--accent)' : '#bdc1c6',
        transition: 'background .14s',
      }}
    >
      <span
        style={{
          position: 'absolute',
          top: 3,
          left: on ? undefined : 3,
          right: on ? 3 : undefined,
          width: 16,
          height: 16,
          borderRadius: '50%',
          background: '#fff',
          transition: 'left .14s, right .14s',
        }}
      />
    </button>
  )
}

export function AccountAvatar({ email, color, size }: { email: string; color: string | null; size: number }): ReactNode {
  return (
    <span
      style={{
        flex: 'none',
        width: size,
        height: size,
        borderRadius: '50%',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        background: color ?? 'var(--accent)',
        color: 'var(--on-accent)',
        fontSize: Math.round(size * 0.45),
        fontWeight: 500,
      }}
    >
      {email.charAt(0).toUpperCase()}
    </span>
  )
}

export function SectionHeading({ children }: { children: ReactNode }) {
  return (
    <div
      style={{
        fontSize: 12,
        fontWeight: 600,
        color: 'var(--text-2)',
        textTransform: 'uppercase',
        letterSpacing: '.4px',
        marginTop: 20,
        marginBottom: 2,
      }}
    >
      {children}
    </div>
  )
}

export function densityPillStyle(active: boolean): CSSProperties {
  return {
    borderRadius: 18,
    padding: '8px 18px',
    fontSize: 13,
    cursor: 'pointer',
    border: `1px solid ${active ? 'var(--accent)' : 'var(--hairline-strong)'}`,
    background: active ? 'var(--accent-soft)' : 'var(--surface)',
    color: active ? 'var(--accent)' : 'var(--text-1)',
  }
}

export function pillButtonStyle(disabled: boolean): CSSProperties {
  return {
    borderRadius: 18,
    padding: '8px 18px',
    fontSize: 13,
    cursor: disabled ? 'default' : 'pointer',
    border: `1px solid ${disabled ? 'var(--accent)' : 'var(--hairline-strong)'}`,
    background: disabled ? 'var(--accent-soft)' : 'var(--surface)',
    color: disabled ? 'var(--accent)' : 'var(--text-1)',
  }
}

export function selectStyle(): CSSProperties {
  return {
    flex: 'none',
    border: '1px solid var(--hairline-strong)',
    borderRadius: 8,
    padding: '8px 12px',
    fontSize: 13,
    color: 'var(--text-1)',
    background: 'var(--surface)',
    cursor: 'pointer',
  }
}

export const timeInputStyle: CSSProperties = {
  border: '1px solid var(--hairline-strong)',
  borderRadius: 8,
  fontSize: 13,
  padding: '6px 8px',
  background: 'var(--surface)',
  color: 'var(--text-1)',
  outline: 'none',
}
