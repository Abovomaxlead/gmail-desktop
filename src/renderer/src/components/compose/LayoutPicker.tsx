/**
 * Compose layout picker: a modal with two tabs — five built-in inline-styled
 * templates and the user's own saved layouts (rename / delete / apply), plus a
 * control to save the current message body as a new layout. Every entry shows
 * a scaled preview of its real HTML. Controlled — owns no composer state and
 * never touches the editable body; the composer applies the html it hands back
 * via onApply/onSaveCurrent.
 */

import { useState } from 'react'
import type { ComposeTemplate } from '../../../../shared/types'
import { useT } from '../../i18n'
import { Check, Trash } from '../icons'
import { ComposeModal } from './ComposeModal'
import { TemplatePreview } from './TemplatePreview'
import { builtinTemplates } from './templates'

export interface LayoutPickerProps {
  open: boolean
  templates: ComposeTemplate[]
  onApply: (html: string) => void
  onSaveCurrent: (name: string) => void
  onRename: (id: number, name: string) => void
  onDelete: (id: number) => void
  onClose: () => void
}

const TAB_BTN = 'flex-1 rounded px-3 py-1.5 text-sm font-medium'
const CARD =
  'flex flex-col items-center gap-2 rounded-lg border border-transparent p-2 hover:border-[var(--accent)] hover:bg-[var(--hover)]'

export function LayoutPicker(props: LayoutPickerProps) {
  const t = useT()
  const [tab, setTab] = useState<'builtin' | 'saved'>('builtin')
  const [renamingId, setRenamingId] = useState<number | null>(null)
  const [renameValue, setRenameValue] = useState('')
  const [saving, setSaving] = useState(false)
  const [saveName, setSaveName] = useState('')

  // Built per render so switching locale re-renders localized templates.
  const builtins = builtinTemplates(t)

  const startRename = (tpl: ComposeTemplate): void => {
    setRenamingId(tpl.id)
    setRenameValue(tpl.name)
  }

  const submitRename = (): void => {
    if (renamingId !== null && renameValue.trim()) {
      props.onRename(renamingId, renameValue.trim())
    }
    setRenamingId(null)
    setRenameValue('')
  }

  const submitSave = (): void => {
    if (saveName.trim()) props.onSaveCurrent(saveName.trim())
    setSaving(false)
    setSaveName('')
  }

  return (
    <ComposeModal open={props.open} title={t('layout.title')} onClose={props.onClose}>
      <div className="mb-3 flex gap-1 rounded bg-[var(--hover)] p-1">
        <button
          type="button"
          onClick={() => setTab('builtin')}
          className={`${TAB_BTN} ${tab === 'builtin' ? 'bg-[var(--surface)] text-[var(--text-1)] shadow-sm' : 'text-[var(--text-2)]'}`}
        >
          {t('layout.builtinTab')}
        </button>
        <button
          type="button"
          onClick={() => setTab('saved')}
          className={`${TAB_BTN} ${tab === 'saved' ? 'bg-[var(--surface)] text-[var(--text-1)] shadow-sm' : 'text-[var(--text-2)]'}`}
        >
          {t('layout.savedTab')}
        </button>
      </div>

      {tab === 'builtin' && (
        <div className="grid grid-cols-3 gap-3">
          {builtins.map((tpl) => (
            <button key={tpl.id} type="button" onClick={() => props.onApply(tpl.html)} className={CARD}>
              <TemplatePreview html={tpl.html} />
              <span className="text-sm font-medium text-[var(--text-1)]">{tpl.name}</span>
            </button>
          ))}
        </div>
      )}

      {tab === 'saved' && (
        <div className="flex flex-col gap-3">
          {props.templates.length === 0 ? (
            <p className="px-1 py-6 text-center text-sm text-[var(--text-2)]">{t('layout.noSaved')}</p>
          ) : (
            <div className="grid grid-cols-3 gap-3">
              {props.templates.map((tpl) => (
                <div key={tpl.id} className={CARD}>
                  <button
                    type="button"
                    onClick={() => props.onApply(tpl.html)}
                    title={t('layout.applyTemplate', { name: tpl.name })}
                    aria-label={t('layout.applyTemplate', { name: tpl.name })}
                  >
                    <TemplatePreview html={tpl.html} />
                  </button>
                  {renamingId === tpl.id ? (
                    <input
                      type="text"
                      autoFocus
                      value={renameValue}
                      onChange={(e) => setRenameValue(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') {
                          e.preventDefault()
                          submitRename()
                        } else if (e.key === 'Escape') {
                          // Cancel the rename only — the modal's capture-phase
                          // Escape would otherwise close the whole picker.
                          e.stopPropagation()
                          setRenamingId(null)
                        }
                      }}
                      className="w-full rounded border border-[var(--hairline-strong)] bg-[var(--surface)] px-2 py-1 text-sm text-[var(--text-1)] outline-none focus:border-[var(--accent)]"
                    />
                  ) : (
                    <span className="w-full truncate text-center text-sm text-[var(--text-1)]" title={tpl.name}>
                      {tpl.name}
                    </span>
                  )}
                  <div className="flex gap-1">
                    <button
                      type="button"
                      onClick={() => startRename(tpl)}
                      title={t('layout.rename')}
                      aria-label={t('layout.rename')}
                      className="rounded px-2 py-1 text-xs text-[var(--text-2)] hover:bg-[var(--hover)]"
                    >
                      {t('layout.rename')}
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        // Deleting a user-authored layout is unrecoverable, so
                        // confirm first like every other destructive action.
                        if (window.confirm(t('layout.deleteConfirm', { name: tpl.name }))) {
                          props.onDelete(tpl.id)
                        }
                      }}
                      title={t('layout.delete')}
                      aria-label={t('layout.delete')}
                      className="flex h-7 w-7 items-center justify-center rounded text-[var(--text-2)] hover:bg-[var(--hover)]"
                    >
                      <Trash size={15} />
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}

          <div className="border-t border-[var(--hairline-strong)] pt-3">
            {saving ? (
              <div className="flex gap-2">
                <input
                  type="text"
                  autoFocus
                  value={saveName}
                  onChange={(e) => setSaveName(e.target.value)}
                  placeholder={t('layout.templateName')}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') {
                      e.preventDefault()
                      submitSave()
                    } else if (e.key === 'Escape') {
                      e.stopPropagation()
                      setSaving(false)
                      setSaveName('')
                    }
                  }}
                  className="flex-1 rounded border border-[var(--hairline-strong)] bg-[var(--surface)] px-2 py-1.5 text-sm text-[var(--text-1)] outline-none focus:border-[var(--accent)]"
                />
                <button
                  type="button"
                  onClick={submitSave}
                  disabled={!saveName.trim()}
                  title={t('layout.saveCurrent')}
                  aria-label={t('layout.saveCurrent')}
                  className="flex items-center justify-center rounded bg-[var(--accent)] px-3 py-1.5 text-white hover:bg-[#1a6ae0] disabled:opacity-40"
                >
                  <Check size={16} />
                </button>
              </div>
            ) : (
              <button
                type="button"
                onClick={() => setSaving(true)}
                className="w-full rounded px-3 py-1.5 text-left text-sm font-medium text-[var(--accent)] hover:bg-[var(--hover)]"
              >
                {t('layout.saveCurrent')}
              </button>
            )}
          </div>
        </div>
      )}
    </ComposeModal>
  )
}
