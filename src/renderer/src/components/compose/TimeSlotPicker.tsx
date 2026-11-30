/**
 * Compose "propose times" picker: reads the account's open calendar slots on
 * open and lets the user check off the ones they want to offer, grouped into
 * a column per local calendar day. Controlled — owns its own load/selection
 * state but no composer state, and never touches the editable body; the
 * Insert button hands the chosen slots to onInsert and the composer decides
 * what to write. These slots are proposals only: nothing is booked or held,
 * and two recipients can pick the same time (see the design spec's fidelity
 * note) — this component must not add any reservation/locking logic.
 */

import { useEffect, useRef, useState } from 'react'
import type { Interval } from '../../../../shared/types'
import { isScopeError } from '../../../../shared/scope'
import { api } from '../../api'
import { useT } from '../../i18n'
import { ComposeModal } from './ComposeModal'
import { LoadingBlock } from '../Spinner'

export interface TimeSlotPickerProps {
  open: boolean
  accountId: number
  onInsert: (slots: Interval[]) => void
  onClose: () => void
}

function dayKey(ms: number): string {
  const d = new Date(ms)
  return `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`
}

function dayLabel(ms: number): string {
  return new Date(ms).toLocaleDateString(undefined, {
    weekday: 'short',
    day: 'numeric',
    month: 'short',
  })
}

function timeLabel(ms: number): string {
  return new Date(ms).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' })
}

export function TimeSlotPicker(props: TimeSlotPickerProps) {
  const t = useT()
  const [slots, setSlots] = useState<Interval[]>([])
  const [selected, setSelected] = useState<Interval[]>([])
  const [loading, setLoading] = useState(false)
  const [scopeError, setScopeError] = useState(false)
  // Distinct from scopeError: anything the IPC handler rethrows rather than
  // converting to a typed ScopeError — offline, a 500, an AuthNeededError, or
  // the 403 accessNotConfigured Google returns when the scopes were granted
  // but the Calendar API was never enabled on the Cloud project. Without this
  // the rejected promise left `loading` true and the picker spun forever.
  const [loadFailed, setLoadFailed] = useState(false)
  // Latest-wins guard: only the newest in-flight request may apply results.
  // Bumped on close too, so a slow request that resolves after the picker is
  // dismissed can't set state on a closed picker.
  const seqRef = useRef(0)

  useEffect(() => {
    if (!props.open) {
      seqRef.current++ // discard any in-flight request now that the picker is closed
      return
    }

    setSelected([])
    setLoading(true)
    setLoadFailed(false)
    const seq = ++seqRef.current
    void api
      .calendarOpenSlots(props.accountId)
      .then((res) => {
        if (seq !== seqRef.current) return
        setLoading(false)
        if (isScopeError(res)) {
          setScopeError(true)
          setSlots([])
        } else {
          setScopeError(false)
          setSlots(res)
        }
      })
      .catch((e: unknown) => {
        if (seq !== seqRef.current) return
        console.warn('[slot-picker] load failed:', e)
        setLoading(false)
        setLoadFailed(true)
        setScopeError(false)
        setSlots([])
      })
  }, [props.open, props.accountId])

  const isSelected = (slot: Interval): boolean =>
    selected.some((s) => s.start === slot.start && s.end === slot.end)

  const toggle = (slot: Interval): void => {
    setSelected((prev) =>
      isSelected(slot)
        ? prev.filter((s) => !(s.start === slot.start && s.end === slot.end))
        : [...prev, slot],
    )
  }

  // Group into a column per local calendar day, in slot order.
  const days: { key: string; label: string; slots: Interval[] }[] = []
  for (const slot of slots) {
    const key = dayKey(slot.start)
    let day = days.find((d) => d.key === key)
    if (!day) {
      day = { key, label: dayLabel(slot.start), slots: [] }
      days.push(day)
    }
    day.slots.push(slot)
  }

  return (
    <ComposeModal
      open={props.open}
      title={t('slots.title')}
      onClose={props.onClose}
      footer={
        <>
          <span className="text-sm text-[var(--text-2)]">
            {t('slots.selected', { count: selected.length })}
          </span>
          <button
            type="button"
            disabled={selected.length === 0}
            onClick={() => props.onInsert(selected)}
            className="rounded bg-[var(--accent)] px-4 py-1.5 text-sm text-white hover:bg-[#1a6ae0] disabled:opacity-40"
          >
            {t('slots.insert')}
          </button>
        </>
      }
    >
      {scopeError ? (
        <p className="px-1 py-6 text-center text-sm text-[var(--text-2)]">{t('slots.reconnectNeeded')}</p>
      ) : loadFailed ? (
        <p className="px-1 py-6 text-center text-sm text-[var(--danger)]">{t('slots.loadFailed')}</p>
      ) : loading ? (
        <LoadingBlock label={t('slots.loading')} padding="24px 4px" />
      ) : days.length === 0 ? (
        <p className="px-1 py-6 text-center text-sm text-[var(--text-2)]">{t('slots.none')}</p>
      ) : (
        <div className="grid grid-cols-[repeat(auto-fit,minmax(150px,1fr))] gap-4">
          {days.map((day) => (
            <div key={day.key} className="flex flex-col gap-1">
              <p className="border-b border-[var(--hairline)] px-1 pb-1 text-xs font-medium text-[var(--text-2)]">
                {day.label}
              </p>
              {day.slots.map((slot) => (
                <label
                  key={slot.start}
                  className="flex cursor-pointer items-center gap-2 rounded px-1 py-1 text-sm text-[var(--text-1)] hover:bg-[var(--hover)]"
                >
                  <input type="checkbox" checked={isSelected(slot)} onChange={() => toggle(slot)} />
                  <span>
                    {timeLabel(slot.start)}–{timeLabel(slot.end)}
                  </span>
                </label>
              ))}
            </div>
          ))}
        </div>
      )}
    </ComposeModal>
  )
}
