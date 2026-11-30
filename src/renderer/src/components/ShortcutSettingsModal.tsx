/**
 * Modal editor for rebinding or disabling keyboard shortcuts in the active
 * scheme. Records a single chord or a two-key sequence from the keyboard,
 * validates it against reserved/invalid keys, warns on conflicts with other
 * bound actions, and reports the resulting per-scheme overrides via
 * `onChange` for App to persist.
 */

import { useEffect, useMemo, useRef, useState } from 'react'
import type { ShortcutScheme } from '../../../shared/settings'
import type { KeyChord, SchemeOverrides, ShortcutAction, ShortcutOverrides } from '../../../shared/shortcuts'
import { useT } from '../i18n'
import {
  applyOverrides,
  bindingsForScheme,
  chordFromEvent,
  editableShortcutRows,
  findConflicts,
  hasPrefixCollision,
  validateChord,
  type ChordEventInput,
  type ShortcutPlatform,
} from '../lib/shortcuts'

type Mode = 'single' | 'sequence'
type Candidate = KeyChord | [KeyChord, KeyChord]

// Modal for rebinding / disabling shortcuts of the active scheme. Same overlay
// shell as ShortcutCheatSheet (fixed backdrop, click-outside closes, capture-
// phase Escape so App's bubble-phase router never sees the key). All edits are
// computed against the props and pushed up via onChange; App persists them.
export function ShortcutSettingsModal({
  scheme,
  platform,
  overrides,
  onChange,
  onClose,
}: {
  scheme: ShortcutScheme
  platform: ShortcutPlatform
  overrides: ShortcutOverrides
  onChange: (next: ShortcutOverrides) => void
  onClose: () => void
}) {
  const t = useT()
  const schemeOverrides: SchemeOverrides = overrides[scheme]
  const groups = useMemo(() => editableShortcutRows(scheme, schemeOverrides, platform, t), [scheme, schemeOverrides, platform, t])

  // The action currently being recorded (null = not recording).
  const [recording, setRecording] = useState<ShortcutAction | null>(null)
  const [mode, setMode] = useState<Mode>('single')
  const [firstChord, setFirstChord] = useState<KeyChord | null>(null)
  const [invalidReason, setInvalidReason] = useState<string | null>(null)

  // Escape closes the modal (unless recording, where it cancels recording).
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      e.stopPropagation()
      if (recording) cancelRecording()
      else onClose()
    }
    document.addEventListener('keydown', onKeyDown, { capture: true })
    return () => document.removeEventListener('keydown', onKeyDown, { capture: true })
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [recording, onClose])

  function cancelRecording() {
    setRecording(null)
    setFirstChord(null)
    setInvalidReason(null)
  }

  function withScheme(next: SchemeOverrides): ShortcutOverrides {
    return { ...overrides, [scheme]: next }
  }
  function withoutAction(action: ShortcutAction): SchemeOverrides {
    const next = { ...schemeOverrides }
    delete next[action]
    return next
  }

  function commit(action: ShortcutAction, keys: Candidate) {
    const effective = applyOverrides(bindingsForScheme(scheme), schemeOverrides)
    if (hasPrefixCollision(effective, keys, action)) {
      alert(t('shortcutEditor.prefixCollision'))
      return
    }
    const conflicts = findConflicts(effective, keys, action)
    if (conflicts.length > 0) {
      const names = conflicts.map((a) => t(descKeyFor(a))).join(', ')
      if (!confirm(t('shortcutEditor.conflict', { actions: names }))) return
    }
    let next: SchemeOverrides = { ...schemeOverrides, [action]: { keys } }
    for (const c of conflicts) next = { ...next, [c]: { keys: null } }
    onChange(withScheme(next))
    cancelRecording()
  }

  // descKey lookup for an action (for naming conflicts). Falls back to the raw
  // action if somehow not in the table.
  function descKeyFor(action: ShortcutAction): string {
    const b = bindingsForScheme(scheme).find((x) => x.action === action)
    return b ? b.descKey : action
  }

  // Record-mode keydown handler on the modal's recorder input.
  function onRecordKeyDown(e: React.KeyboardEvent) {
    if (!recording) return
    e.preventDefault()
    e.stopPropagation()
    const snap: ChordEventInput = { key: e.key, shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, metaKey: e.metaKey, altKey: e.altKey }
    // Ignore lone modifier keydowns while waiting.
    if (snap.key === 'Control' || snap.key === 'Meta' || snap.key === 'Alt' || snap.key === 'Shift') return
    const v = validateChord(snap, scheme, platform)
    if (!v.ok) {
      setInvalidReason(v.reasonKey)
      return
    }
    setInvalidReason(null)
    const chord = chordFromEvent(snap)
    if (mode === 'single') {
      commit(recording, chord)
      return
    }
    if (firstChord === null) {
      setFirstChord(chord)
      return
    }
    commit(recording, [firstChord, chord])
  }

  function startRecording(action: ShortcutAction) {
    setRecording(action)
    setMode('single')
    setFirstChord(null)
    setInvalidReason(null)
  }
  function disable(action: ShortcutAction) {
    onChange(withScheme({ ...schemeOverrides, [action]: { keys: null } }))
  }
  function reset(action: ShortcutAction) {
    onChange(withScheme(withoutAction(action)))
  }
  function resetAll() {
    onChange(withScheme({}))
  }

  const recorderRef = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (recording) recorderRef.current?.focus()
  }, [recording])

  return (
    <div className="fixed inset-0 z-30 grid place-items-center bg-black/40" onClick={onClose}>
      <div
        role="dialog"
        aria-label={t('shortcutEditor.title')}
        onClick={(e) => e.stopPropagation()}
        className="max-h-[80vh] w-[560px] overflow-y-auto rounded-2xl p-6"
        style={{ background: 'var(--surface-raised)', color: 'var(--text-1)', boxShadow: '0 8px 28px rgba(0,0,0,.35)' }}
      >
        <div className="mb-4 flex items-center justify-between">
          <h2 style={{ fontSize: 16, fontWeight: 600 }}>{t('shortcutEditor.title')}</h2>
          <button type="button" aria-label={t('common.close')} onClick={onClose} className="rounded-full px-2 py-1 text-[var(--text-2)] hover:bg-[var(--hover)]">
            ✕
          </button>
        </div>

        {groups.map((g) => (
          <div key={g.group} className="mb-4">
            <div style={{ fontSize: 12, fontWeight: 600, color: 'var(--text-2)', textTransform: 'uppercase', letterSpacing: '.04em', marginBottom: 6 }}>
              {t(g.labelKey)}
            </div>
            {g.rows.map((row) => (
              <div key={row.action} className="flex items-center justify-between gap-2 py-1.5" style={{ borderTop: '1px solid var(--hairline)' }}>
                <span style={{ fontSize: 13 }}>{t(row.descKey)}</span>
                <div className="flex items-center gap-2">
                  {recording === row.action ? (
                    <div
                      ref={recorderRef}
                      tabIndex={0}
                      onKeyDown={onRecordKeyDown}
                      className="rounded-md px-2 py-1 text-[12px] outline-none"
                      style={{ background: 'var(--hover)', border: '1px solid var(--accent)' }}
                    >
                      <div className="mb-1 flex gap-1">
                        <button type="button" onClick={() => setMode('single')} aria-pressed={mode === 'single'} style={{ fontWeight: mode === 'single' ? 700 : 400 }}>
                          {t('shortcutEditor.mode.single')}
                        </button>
                        <span>·</span>
                        <button type="button" onClick={() => setMode('sequence')} aria-pressed={mode === 'sequence'} style={{ fontWeight: mode === 'sequence' ? 700 : 400 }}>
                          {t('shortcutEditor.mode.sequence')}
                        </button>
                      </div>
                      <div>
                        {invalidReason
                          ? t(invalidReason)
                          : mode === 'sequence' && firstChord === null
                            ? t('shortcutEditor.capture.first')
                            : mode === 'sequence'
                              ? t('shortcutEditor.capture.second')
                              : t('shortcutEditor.recording')}
                      </div>
                      <button type="button" onClick={cancelRecording} className="mt-1 text-[var(--text-2)]">
                        {t('shortcutEditor.cancel')}
                      </button>
                    </div>
                  ) : (
                    <>
                      <kbd
                        style={{ fontSize: 12, fontFamily: 'inherit', color: 'var(--text-2)', background: 'var(--hover)', borderRadius: 6, padding: '2px 8px' }}
                      >
                        {row.disabled ? t('shortcutEditor.disabled') : row.keys}
                      </kbd>
                      <button type="button" onClick={() => startRecording(row.action)} className="text-[12px] text-[var(--accent)] hover:underline">
                        {t('shortcutEditor.record')}
                      </button>
                      {!row.disabled && (
                        <button type="button" onClick={() => disable(row.action)} className="text-[12px] text-[var(--text-2)] hover:underline">
                          {t('shortcutEditor.disable')}
                        </button>
                      )}
                      {row.overridden && (
                        <button type="button" onClick={() => reset(row.action)} className="text-[12px] text-[var(--text-2)] hover:underline">
                          {t('shortcutEditor.reset')}
                        </button>
                      )}
                    </>
                  )}
                </div>
              </div>
            ))}
          </div>
        ))}

        <div className="mt-4 flex justify-end">
          <button type="button" onClick={resetAll} className="text-[12px] text-[var(--text-2)] hover:underline">
            {t('shortcutEditor.resetAll')}
          </button>
        </div>
      </div>
    </div>
  )
}
