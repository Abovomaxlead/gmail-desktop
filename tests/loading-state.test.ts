// Tests: loadingState — spinner/empty placeholder choice and the activity-bar busy fold.

import { describe, it, expect } from 'vitest'
import { isBusy, loadPlaceholder } from '../src/renderer/src/lib/loadingState'

describe('loadPlaceholder', () => {
  it('renders content whenever there is content, loading or not', () => {
    expect(loadPlaceholder({ hasContent: true, loading: false, spinnerReady: false })).toBe('content')
    expect(loadPlaceholder({ hasContent: true, loading: true, spinnerReady: true })).toBe('content')
  })

  it('shows the spinner once the delay has elapsed on an empty pane', () => {
    expect(loadPlaceholder({ hasContent: false, loading: true, spinnerReady: true })).toBe('spinner')
  })

  it('shows nothing while a load is still inside the spinner delay', () => {
    // The point of 'blank': a fast local read must not flash a spinner, and
    // must not flash the empty state either.
    expect(loadPlaceholder({ hasContent: false, loading: true, spinnerReady: false })).toBe('blank')
  })

  it('shows the empty state only when the load has finished with nothing', () => {
    expect(loadPlaceholder({ hasContent: false, loading: false, spinnerReady: false })).toBe('empty')
    // A stale spinnerReady must not keep the spinner up after the load ended.
    expect(loadPlaceholder({ hasContent: false, loading: false, spinnerReady: true })).toBe('empty')
  })
})

describe('isBusy', () => {
  const idle = { list: false, reader: false, refresh: false, remoteSearch: false }

  it('is false when nothing is in flight', () => {
    expect(isBusy(idle)).toBe(false)
  })

  it('is true when any single source is in flight', () => {
    expect(isBusy({ ...idle, list: true })).toBe(true)
    expect(isBusy({ ...idle, reader: true })).toBe(true)
    expect(isBusy({ ...idle, refresh: true })).toBe(true)
    expect(isBusy({ ...idle, remoteSearch: true })).toBe(true)
  })

  it('stays true while several sources overlap', () => {
    expect(isBusy({ list: true, reader: true, refresh: true, remoteSearch: true })).toBe(true)
  })
})
