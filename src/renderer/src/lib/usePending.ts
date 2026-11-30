/**
 * Renderer hooks behind the app's loading indicators.
 *
 * `usePending` hands back a `track()` wrapper that counts in-flight promises
 * and exposes one boolean for "a request of this class is running" — overlapping
 * requests can't switch the flag off early. `useDelayedFlag` holds a flag back
 * until it has been true for a moment, so indicators appear for real waits and
 * never flicker on loads that resolve in a few milliseconds.
 */

import { useCallback, useEffect, useRef, useState } from 'react'

/** Milliseconds a load must last before its spinner appears. */
export const SPINNER_DELAY_MS = 180

export function usePending(): { pending: boolean; track: <T>(p: Promise<T>) => Promise<T> } {
  const inFlight = useRef(0)
  const [pending, setPending] = useState(false)
  const track = useCallback(<T,>(p: Promise<T>): Promise<T> => {
    inFlight.current += 1
    setPending(true)
    return p.finally(() => {
      inFlight.current -= 1
      // Only the last request standing clears the flag.
      if (inFlight.current <= 0) {
        inFlight.current = 0
        setPending(false)
      }
    })
  }, [])
  return { pending, track }
}

/**
 * `active` delayed on the rising edge by `delayMs`, and cleared immediately on
 * the falling edge: indicators show up only for waits the user can feel, and
 * disappear the instant the wait is over.
 */
export function useDelayedFlag(active: boolean, delayMs: number = SPINNER_DELAY_MS): boolean {
  const [visible, setVisible] = useState(false)
  useEffect(() => {
    if (!active) {
      setVisible(false)
      return
    }
    const id = setTimeout(() => setVisible(true), delayMs)
    return () => clearTimeout(id)
  }, [active, delayMs])
  return visible
}
