// Tests: inbox-customization (round 1) pure mapping helpers — the layout knobs
// that map a user setting to a concrete CSS/geometry value.

import { describe, it, expect } from 'vitest'
import {
  attachmentsAbove,
  listColumnsTemplate,
  sidebarWidthPx,
  readerMaxWidth,
  uiZoom,
  visibleSystemViews,
  DEFAULT_SETTINGS,
} from '../src/shared/settings'

describe('listColumnsTemplate', () => {
  it('maps each width to a grid-columns template with a flexible reader track', () => {
    expect(listColumnsTemplate('narrow')).toBe('minmax(300px,340px) 1fr')
    expect(listColumnsTemplate('normal')).toBe('minmax(340px,420px) 1fr')
    expect(listColumnsTemplate('wide')).toBe('minmax(420px,520px) 1fr')
  })
})

describe('sidebarWidthPx', () => {
  it('maps each width to a pixel value', () => {
    expect(sidebarWidthPx('narrow')).toBe(208)
    expect(sidebarWidthPx('normal')).toBe(256)
    expect(sidebarWidthPx('wide')).toBe(304)
  })
})

describe('readerMaxWidth', () => {
  it('caps a comfortable reader and leaves a full reader uncapped', () => {
    expect(readerMaxWidth('comfortable')).toBe('720px')
    expect(readerMaxWidth('full')).toBeUndefined()
  })
})

describe('uiZoom', () => {
  it('converts a percentage scale to a zoom factor', () => {
    expect(uiZoom(100)).toBe(1)
    expect(uiZoom(90)).toBeCloseTo(0.9)
    expect(uiZoom(125)).toBeCloseTo(1.25)
  })
})

describe('visibleSystemViews', () => {
  const all = ['inbox', 'starred', 'sent', 'spam', 'trash']
  it('drops hidden keys while preserving the original order', () => {
    expect(visibleSystemViews(all, ['spam', 'starred'])).toEqual(['inbox', 'sent', 'trash'])
  })
  it('returns every key when nothing is hidden', () => {
    expect(visibleSystemViews(all, [])).toEqual(all)
  })
})

describe('attachmentsAbove', () => {
  it('puts the chip list before the body only for the top placement', () => {
    expect(attachmentsAbove('top')).toBe(true)
    expect(attachmentsAbove('bottom')).toBe(false)
  })
})

describe('DEFAULT_SETTINGS (round 1 additions preserve current behavior)', () => {
  it('leads the message with its attachments', () => {
    // The one intentionally behavior-changing default: attachments used to
    // render after the body.
    expect(DEFAULT_SETTINGS.attachmentsPosition).toBe('top')
  })

  it('defaults are opt-in / no visual change', () => {
    expect(DEFAULT_SETTINGS.uiScale).toBe(100)
    expect(DEFAULT_SETTINGS.paneLayout).toBe('right')
    expect(DEFAULT_SETTINGS.listWidth).toBe('normal')
    expect(DEFAULT_SETTINGS.sidebarWidth).toBe('normal')
    expect(DEFAULT_SETTINGS.readerWidth).toBe('full')
    expect(DEFAULT_SETTINGS.hiddenSystemViews).toEqual([])
    expect(DEFAULT_SETTINGS.sidebarDensity).toBe('comfortable')
  })
})
