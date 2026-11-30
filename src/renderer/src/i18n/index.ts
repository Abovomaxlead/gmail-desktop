/**
 * i18n runtime: resolves translation keys against the current locale (en/nl),
 * interpolates `{name}`-style placeholders, and exposes both a plain `t`
 * function and a reactive `useT` hook that re-renders on locale change.
 */

import { useSyncExternalStore } from 'react'
import { en } from './en'
import { nl } from './nl'

export type Locale = 'en' | 'nl'
export type TranslationKey = keyof typeof en
export type Vars = Record<string, string | number>
// The threaded-translator shape passed into pure functions (lib/, shared/).
// Deliberately keyed by plain string so those modules stay decoupled from the
// full key union (shared/ must not import the renderer key type).
export type TFunction = (key: string, vars?: Vars) => string

const locales: Record<Locale, Record<string, string>> = { en, nl }

// Module-level current locale + a tiny subscription so React re-renders when it
// changes (useT below wires it through useSyncExternalStore). Starts at 'en';
// App applies the persisted appLanguage on load.
let current: Locale = 'en'
const subscribers = new Set<() => void>()
const warned = new Set<string>()

const DEV: boolean = (() => {
  try {
    return Boolean((import.meta as unknown as { env?: { DEV?: boolean } }).env?.DEV)
  } catch {
    return false
  }
})()

export function getLocale(): Locale {
  return current
}

export function setLocale(locale: Locale): void {
  if (locale === current) return
  current = locale
  for (const cb of subscribers) cb()
}

function subscribe(cb: () => void): () => void {
  subscribers.add(cb)
  return () => {
    subscribers.delete(cb)
  }
}

function interpolate(template: string, vars?: Vars): string {
  if (!vars) return template
  return template.replace(/\{(\w+)\}/g, (match, key: string) => (key in vars ? String(vars[key]) : match))
}

/**
 * Resolve a key in the current locale, filling `{name}` placeholders from
 * `vars`. A key missing from the current locale falls back to the English
 * string; a key missing everywhere returns the key itself. Missing keys /
 * missing translations warn once per key in dev.
 */
export function translate(key: string, vars?: Vars): string {
  const table = locales[current]
  let value = table[key]
  if (value === undefined) {
    value = (en as Record<string, string>)[key]
    if (value === undefined) {
      if (DEV && !warned.has(key)) {
        warned.add(key)
        console.warn(`[i18n] missing translation key: ${key}`)
      }
      return key
    }
    if (current !== 'en' && DEV && !warned.has(key)) {
      warned.add(key)
      console.warn(`[i18n] missing ${current} translation for: ${key}`)
    }
  }
  return interpolate(value, vars)
}

// Non-reactive translator for module scope, pure functions and tests. Reads the
// current locale at call time.
export const t: TFunction = translate

/**
 * React hook returning the translator. Subscribes the calling component to
 * locale changes via useSyncExternalStore, so switching the app language
 * re-renders the whole tree. The returned function is `translate` itself
 * (stable identity); re-rendering is driven by the store snapshot changing.
 */
export function useT(): TFunction {
  useSyncExternalStore(subscribe, getLocale, getLocale)
  return translate
}
