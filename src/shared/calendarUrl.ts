/**
 * Builds Google Calendar "create event" template URLs for the time slots the
 * composer proposes. The recipient clicks one and lands on a prefilled event
 * form. Nothing is booked or held on the sender's calendar — see the design
 * spec's fidelity note. Pure.
 */

const RENDER = 'https://calendar.google.com/calendar/render'

// Calendar wants basic-format UTC: 20260727T090000Z.
function compactUtc(ms: number): string {
  return new Date(ms).toISOString().replace(/[-:]/g, '').replace(/\.\d{3}/, '')
}

export function templateEventUrl(opts: { title: string; start: number; end: number }): string {
  const params = new URLSearchParams({
    action: 'TEMPLATE',
    text: opts.title,
    dates: `${compactUtc(opts.start)}/${compactUtc(opts.end)}`,
  })
  return `${RENDER}?${params.toString()}`
}
