/**
 * Shared modal shell for the compose pickers that need more room than a
 * toolbar popover allows (Drive, propose-times, layout). Centres a card over
 * the whole app window rather than inside the ~560px compose panel, which is
 * the cramped thing. Owns only its chrome: backdrop, header, scroll container
 * and Escape — the picker supplies the body and all behaviour.
 */

import { useEffect, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { useT } from '../../i18n'
import { Close } from '../icons'

export interface ComposeModalProps {
  open: boolean
  title: string
  onClose: () => void
  children: ReactNode
  /** Footer content pinned below the scroll area (e.g. a count + Insert). */
  footer?: ReactNode
}

export function ComposeModal(props: ComposeModalProps) {
  const t = useT()
  const { open, onClose } = props

  // Capture phase + stopPropagation, matching ShortcutCheatSheet: App runs a
  // bubble-phase shortcut router and the composer has its own key handling, so
  // a plain listener would let one Escape both close this modal and trigger
  // whatever else is listening (up to and including closing the composer).
  useEffect(() => {
    if (!open) return
    const onKeyDown = (e: KeyboardEvent): void => {
      if (e.key !== 'Escape') return
      e.stopPropagation()
      onClose()
    }
    document.addEventListener('keydown', onKeyDown, { capture: true })
    return () => document.removeEventListener('keydown', onKeyDown, { capture: true })
  }, [open, onClose])

  if (!open) return null

  // Portalled to document.body rather than rendered where it is mounted. Two
  // reasons, both load-bearing: the composer root is itself `fixed z-[60]`, so
  // a modal nested inside it fights its stacking context; and `.compose-in`
  // animates a transform, which makes the composer the containing block for
  // any `position: fixed` descendant while it runs — a modal opened in that
  // window would centre on the compose panel instead of the viewport.
  return createPortal(
    <div
      className="fixed inset-0 z-[70] grid place-items-center bg-black/40 p-4"
      onClick={onClose}
    >
      <div
        className="menu-in flex max-h-[80vh] w-[640px] max-w-[90vw] flex-col rounded-lg border border-[var(--hairline-strong)] bg-[var(--surface)] shadow-[0_8px_32px_rgba(0,0,0,.35)]"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex flex-none items-center justify-between border-b border-[var(--hairline)] px-4 py-3">
          <h2 className="text-base font-medium text-[var(--text-1)]">{props.title}</h2>
          <button
            type="button"
            onClick={onClose}
            title={t('composer.close')}
            aria-label={t('composer.close')}
            className="flex h-7 w-7 items-center justify-center rounded text-[var(--text-2)] hover:bg-[var(--hover)]"
          >
            <Close size={18} />
          </button>
        </div>
        <div className="flex-1 overflow-y-auto px-4 py-3">{props.children}</div>
        {props.footer && (
          <div className="flex flex-none items-center justify-between border-t border-[var(--hairline)] px-4 py-3">
            {props.footer}
          </div>
        )}
      </div>
    </div>,
    document.body,
  )
}
