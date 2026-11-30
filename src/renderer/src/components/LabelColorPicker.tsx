/**
 * Compact label color chooser: a single swatch button that opens a small
 * popover with Gmail's fixed palette plus a "none" option. Shared by the label
 * manager rows and the new-label form so both stay calm and consistent.
 */

import { useEffect, useRef, useState } from 'react'
import { GMAIL_LABEL_COLORS } from '../../../shared/labelColors'
import { labelColorName } from '../lib/labelColorNames'
import { useT } from '../i18n'
import { Check } from './icons'

export interface LabelColorPickerProps {
  value: string | null
  onSelect: (colorBg: string | null, colorText: string | null) => void
  title?: string
}

export function LabelColorPicker({ value, onSelect, title }: LabelColorPickerProps) {
  const t = useT()
  const [open, setOpen] = useState(false)
  const ref = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!open) return
    const onOutside = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false)
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false)
    }
    document.addEventListener('mousedown', onOutside)
    document.addEventListener('keydown', onKey)
    return () => {
      document.removeEventListener('mousedown', onOutside)
      document.removeEventListener('keydown', onKey)
    }
  }, [open])

  const label = title ?? t('labels.setColor')

  return (
    <div ref={ref} className="relative">
      <button
        type="button"
        title={label}
        aria-label={label}
        onClick={() => setOpen((o) => !o)}
        className="h-5 w-5 rounded border border-[var(--hairline-strong)]"
        style={value ? { background: value } : undefined}
      />
      {open && (
        <div className="absolute right-0 z-30 mt-1 w-max rounded-lg border border-[var(--hairline-strong)] bg-[var(--surface)] p-2 shadow-lg">
          <div className="grid grid-cols-4 gap-1">
            {GMAIL_LABEL_COLORS.map((c) => (
              <button
                key={c.bg}
                type="button"
                title={labelColorName(c.bg, t)}
                aria-label={labelColorName(c.bg, t)}
                onClick={() => {
                  onSelect(c.bg, c.text)
                  setOpen(false)
                }}
                className={`grid h-6 w-6 place-items-center rounded ${
                  value === c.bg ? 'ring-2 ring-[var(--text-1)]' : 'border border-[var(--hairline-strong)]'
                }`}
                style={{ background: c.bg }}
              >
                {value === c.bg && <Check size={12} style={{ color: c.text }} />}
              </button>
            ))}
          </div>
          <button
            type="button"
            onClick={() => {
              onSelect(null, null)
              setOpen(false)
            }}
            className="mt-1.5 w-full rounded px-2 py-1 text-left text-sm hover:bg-[var(--hover)]"
          >
            {t('labels.none')}
          </button>
        </div>
      )}
    </div>
  )
}
