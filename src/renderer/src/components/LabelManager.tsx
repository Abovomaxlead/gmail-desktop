/**
 * User-label management UI: a create form (name + color swatch) and a list of
 * existing user labels with rename/recolor/delete controls. Exports the body
 * (`LabelManagerBody`, also embedded in the Settings Labels tab) and a modal
 * wrapper (`LabelManager`) that hosts it in an overlay dialog.
 */

import { useState } from 'react'
import type { LabelRow } from '../../../shared/types'
import { Close, Dot } from './icons'
import { useT } from '../i18n'
import { LabelColorPicker } from './LabelColorPicker'

import { GMAIL_LABEL_COLORS } from '../../../shared/labelColors'
export { GMAIL_LABEL_COLORS }

export interface LabelManagerProps {
  labels: LabelRow[]
  onCreate: (name: string, colorBg?: string, colorText?: string) => void
  onRename: (label: LabelRow, name: string) => void
  onSetColor: (label: LabelRow, colorBg: string | null, colorText: string | null) => void
  onDelete: (label: LabelRow) => void
}

// Create form + user-label list. Rendered both inside the modal (below) and
// inline inside the settings Labels tab.
export function LabelManagerBody({ labels, onCreate, onRename, onSetColor, onDelete }: LabelManagerProps) {
  const t = useT()
  const [name, setName] = useState('')
  const [color, setColor] = useState<{ bg: string; text: string } | null>(null)
  const users = labels.filter((l) => l.type === 'user')

  return (
    <>
        <div className="mb-3 flex items-center gap-1.5">
          <input
            className="flex-1 rounded border border-[var(--hairline-strong)] px-2 py-1 text-sm outline-none focus:border-[var(--accent)]"
            placeholder={t('labels.newPlaceholder')}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <LabelColorPicker
            value={color?.bg ?? null}
            onSelect={(bg, text) => setColor(bg && text ? { bg, text } : null)}
          />
          <button
            disabled={!name.trim()}
            onClick={() => {
              onCreate(name.trim(), color?.bg, color?.text)
              setName('')
              setColor(null)
            }}
            className="rounded-full px-3 py-1 text-sm hover:bg-[var(--hover)] disabled:opacity-50"
          >
            {t('labels.create')}
          </button>
        </div>
        {users.map((l) => (
          <div key={l.id} className="flex items-center gap-1.5 py-1">
            <Dot size={12} style={{ color: l.color ?? 'var(--text-3)' }} />
            <span className="flex-1">{l.name}</span>
            <LabelColorPicker value={l.color ?? null} onSelect={(bg, text) => onSetColor(l, bg, text)} />
            <button
              onClick={() => {
                const n = prompt(t('labels.renamePrompt'), l.name)
                if (n?.trim()) onRename(l, n.trim())
              }}
              className="rounded-full px-2 py-0.5 text-sm hover:bg-[var(--hover)]"
            >
              {t('labels.rename')}
            </button>
            <button
              onClick={() => {
                if (confirm(t('labels.deleteConfirm', { name: l.name }))) onDelete(l)
              }}
              className="rounded-full px-2 py-0.5 text-sm hover:bg-[var(--hover)]"
            >
              {t('labels.delete')}
            </button>
          </div>
        ))}
    </>
  )
}

export function LabelManager({ onClose, ...body }: LabelManagerProps & { onClose: () => void }) {
  const t = useT()
  return (
    <div className="fixed inset-0 z-20 grid place-items-center bg-black/40">
      <div className="scale-in max-h-[70vh] w-[420px] overflow-y-auto rounded-2xl bg-[var(--surface)] p-4 shadow-2xl">
        <div className="mb-3 flex items-center justify-between">
          <b>{t('labels.manage')}</b>
          <button onClick={onClose} aria-label={t('common.close')} className="flex items-center rounded-full p-1.5 hover:bg-[var(--hover)]">
            <Close size={16} />
          </button>
        </div>
        <LabelManagerBody {...body} />
      </div>
    </div>
  )
}
