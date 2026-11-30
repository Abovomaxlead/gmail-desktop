// Tests: Gmail label color mapping — maps design colors to foreground/background pairs.

import { expect, test } from 'vitest'
import { mapLabelColorToDesignPair } from '../src/renderer/src/lib/labelColor'

test('maps a design work-blue color to the work chip pair', () => {
  expect(mapLabelColorToDesignPair('#0b57d0')).toEqual({ fg: '#0b57d0', bg: '#e8f0fe' })
})

test('maps a design finance-green color to the finance chip pair', () => {
  expect(mapLabelColorToDesignPair('#188038')).toEqual({ fg: '#188038', bg: '#e6f4ea' })
})

test('maps a design travel-teal color to the travel chip pair', () => {
  expect(mapLabelColorToDesignPair('#12a4af')).toEqual({ fg: '#00777f', bg: '#e0f7f9' })
})

test('maps a design news-purple color to the news chip pair', () => {
  expect(mapLabelColorToDesignPair('#8430ce')).toEqual({ fg: '#8430ce', bg: '#f3e8fd' })
})

test('maps a design promo-orange color to the promo chip pair', () => {
  expect(mapLabelColorToDesignPair('#e37400')).toEqual({ fg: '#b06000', bg: '#fef7e0' })
})

test('maps a Gmail palette green (#16a766) to the nearest pair, finance', () => {
  expect(mapLabelColorToDesignPair('#16a766')).toEqual({ fg: '#188038', bg: '#e6f4ea' })
})

test('maps a Gmail palette blue (#4a86e8) to the nearest pair, social', () => {
  expect(mapLabelColorToDesignPair('#4a86e8')).toEqual({ fg: '#1a73e8', bg: '#e8f0fe' })
})

test('maps a Gmail palette red-orange (#fb4c2f) to the nearest pair, promo', () => {
  expect(mapLabelColorToDesignPair('#fb4c2f')).toEqual({ fg: '#b06000', bg: '#fef7e0' })
})

test('falls back to neutral gray when the label has no color', () => {
  expect(mapLabelColorToDesignPair(null)).toEqual({ fg: '#5f6368', bg: '#f1f3f4' })
  expect(mapLabelColorToDesignPair(undefined)).toEqual({ fg: '#5f6368', bg: '#f1f3f4' })
})

test('falls back to neutral gray for an unparseable color string', () => {
  expect(mapLabelColorToDesignPair('not-a-color')).toEqual({ fg: '#5f6368', bg: '#f1f3f4' })
})
