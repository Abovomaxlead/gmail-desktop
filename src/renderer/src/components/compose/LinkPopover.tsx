/**
 * Compose insert-link popover: display-text and web-address fields with
 * Enter/Escape handling. Controlled — owns no composer state and never
 * touches the editable body; the composer applies the value.
 */

import { useT } from '../../i18n'

export interface LinkPopoverProps {
  open: boolean
  text: string
  url: string
  error: boolean
  onText: (v: string) => void
  onUrl: (v: string) => void
  onApply: () => void
  onClose: () => void
}

export function LinkPopover(props: LinkPopoverProps) {
  const t = useT()
  if (!props.open) return null
  return (
    <>
      <div className="fixed inset-0 z-40" onClick={props.onClose} />
      <div className="menu-in absolute bottom-full left-0 z-50 mb-2 w-[280px] rounded-lg border border-[var(--hairline-strong)] bg-[var(--surface)] p-3 shadow-[0_2px_10px_rgba(0,0,0,.2)]">
        <label className="mb-1 block text-xs font-medium text-[var(--text-2)]">
          {t('composer.linkText')}
        </label>
        <input
          type="text"
          value={props.text}
          onChange={(e) => props.onText(e.target.value)}
          placeholder={t('composer.linkTextPlaceholder')}
          className="mb-2.5 w-full rounded border border-[var(--hairline-strong)] bg-[var(--surface)] px-2 py-1.5 text-sm text-[var(--text-1)] outline-none focus:border-[var(--accent)]"
        />
        <label className="mb-1 block text-xs font-medium text-[var(--text-2)]">
          {t('composer.linkUrl')}
        </label>
        <input
          type="text"
          value={props.url}
          autoFocus
          onChange={(e) => props.onUrl(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault()
              props.onApply()
            } else if (e.key === 'Escape') {
              props.onClose()
            }
          }}
          placeholder={t('composer.linkUrlPlaceholder')}
          className="mb-3 w-full rounded border border-[var(--hairline-strong)] bg-[var(--surface)] px-2 py-1.5 text-sm text-[var(--text-1)] outline-none focus:border-[var(--accent)]"
        />
        {props.error && (
          <p className="px-3 pb-2 text-xs text-[var(--danger)]">{t('composer.invalidUrl')}</p>
        )}
        <div className="flex justify-end gap-2">
          <button
            type="button"
            onClick={props.onClose}
            className="rounded px-3 py-1.5 text-sm text-[var(--text-2)] hover:bg-[var(--hover)]"
          >
            {t('common.cancel')}
          </button>
          <button
            type="button"
            onClick={props.onApply}
            disabled={!props.url.trim()}
            className="rounded bg-[var(--accent)] px-3 py-1.5 text-sm font-medium text-white hover:bg-[#1a6ae0] disabled:opacity-40"
          >
            {t('composer.applyLink')}
          </button>
        </div>
      </div>
    </>
  )
}
