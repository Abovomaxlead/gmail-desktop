/**
 * The app's shared loading visuals: `Spinner` (a small rotating ring that
 * inherits the host element's `color`), `LoadingBlock` (centred spinner plus a
 * localized line, for a pane that has nothing to show yet) and `ActivityBar`
 * (the thin indeterminate bar under the account switcher that appears whenever
 * any tracked request is in flight). Motion lives in index.css (`.spinner`,
 * `.activity-bar*`), which also softens both under prefers-reduced-motion.
 */

import { useT } from '../i18n'

/**
 * Rotating ring, sized in px and drawn in `currentColor`. Decorative by
 * default: the surrounding text carries the meaning. Pass `label` where the
 * spinner stands alone (e.g. inside an icon button) so it gets announced.
 */
export function Spinner({ size = 16, className, label }: { size?: number; className?: string; label?: string }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={2.4}
      strokeLinecap="round"
      className={`spinner${className ? ` ${className}` : ''}`}
      role={label ? 'img' : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
    >
      {/* Faint full ring + a bright quarter arc: the arc is what reads as motion. */}
      <circle cx="12" cy="12" r="9" opacity="0.25" />
      <path d="M21 12a9 9 0 0 0-9-9" />
    </svg>
  )
}

/**
 * Placeholder for a pane still waiting on its first content: a spinner over a
 * localized line, announced politely so a screen reader hears the wait too.
 * `padding` lets a big pane (thread list, reader) centre it vertically while a
 * small dropdown keeps it tight.
 */
export function LoadingBlock({ label, padding = '80px 20px' }: { label: string; padding?: string }) {
  return (
    <div
      role="status"
      aria-live="polite"
      className="fade-in flex flex-col items-center justify-center gap-2.5 text-center text-sm text-[var(--text-2)]"
      style={{ padding }}
    >
      <Spinner size={22} />
      <span>{label}</span>
    </div>
  )
}

/**
 * 2px indeterminate progress bar. The track is always in the layout so the
 * content below never shifts when a load starts; only the moving fill is
 * conditional. `active` is expected to already be delay-gated by the caller
 * (useDelayedFlag), so instant local reads don't blink it.
 */
export function ActivityBar({ active }: { active: boolean }) {
  const t = useT()
  return (
    <div className="activity-bar mx-2 h-0.5 flex-none overflow-hidden rounded-full" aria-hidden={!active}>
      {active && (
        <div
          role="progressbar"
          aria-label={t('loading.busy')}
          aria-valuetext={t('loading.busy')}
          className="activity-bar-fill"
        />
      )}
    </div>
  )
}
