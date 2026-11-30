/**
 * Pure decision helpers for the renderer's loading feedback. `loadPlaceholder`
 * picks what a pane shows while it has nothing to render yet (content, spinner,
 * blank, or a real empty state) and `isBusy` folds App's per-source in-flight
 * flags into the single "something is loading" signal that drives the activity
 * bar. Kept free of React so both are unit-testable.
 */

/**
 * What a pane should render in place of its content.
 * - `content`: there is something to show, render it.
 * - `spinner`: still loading and the spinner delay has elapsed.
 * - `blank`: still loading but too briefly to be worth a spinner (a local
 *   SQLite read usually lands inside the delay) — showing nothing beats
 *   flashing a spinner, and beats flashing a false "nothing here".
 * - `empty`: the load finished and there genuinely is nothing.
 */
export type Placeholder = 'content' | 'spinner' | 'blank' | 'empty'

export function loadPlaceholder({
  hasContent,
  loading,
  spinnerReady,
}: {
  hasContent: boolean
  loading: boolean
  // True once `loading` has been continuously true for the spinner delay
  // (see useDelayedFlag). Content always wins over both.
  spinnerReady: boolean
}): Placeholder {
  if (hasContent) return 'content'
  if (loading) return (spinnerReady ? 'spinner' : 'blank')
  return 'empty'
}

/**
 * The in-flight sources App tracks. Each is a request class rather than a
 * single request: `list` covers store reads for the visible list, `refresh`
 * covers Gmail fetches kicked off by the refresh button / view switches.
 */
export type ActivitySources = {
  list: boolean
  reader: boolean
  refresh: boolean
  remoteSearch: boolean
}

/** True when any tracked request is still running. */
export function isBusy(sources: ActivitySources): boolean {
  return sources.list || sources.reader || sources.refresh || sources.remoteSearch
}
