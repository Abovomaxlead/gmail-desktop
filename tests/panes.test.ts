// Tests: Shell panes — URL validation, bounds, and navigation.

import { describe, expect, test } from 'vitest'
import {
  isAllowedPaneUrl,
  isMeetMeetingUrl,
  isMeetUrl,
  navDecision,
  paneBounds,
  permissionDecision,
  popupCompletion,
  shouldBounceMeetExternal,
} from '../src/main/shell/panes'
import { RAIL_WIDTH } from '../src/shared/types'

describe('paneBounds', () => {
  test('offsets x by the rail width and fills the rest of the content area', () => {
    expect(paneBounds(1200, 800)).toEqual({ x: RAIL_WIDTH, y: 0, width: 1200 - RAIL_WIDTH, height: 800 })
  })
  test('tracks arbitrary window sizes', () => {
    expect(paneBounds(500, 300)).toEqual({ x: RAIL_WIDTH, y: 0, width: 500 - RAIL_WIDTH, height: 300 })
  })
})

describe('isAllowedPaneUrl', () => {
  test('allows google.com and its subdomains over https', () => {
    expect(isAllowedPaneUrl('https://google.com/')).toBe(true)
    expect(isAllowedPaneUrl('https://chat.google.com/')).toBe(true)
    expect(isAllowedPaneUrl('https://meet.google.com/abc')).toBe(true)
    expect(isAllowedPaneUrl('https://accounts.google.com/signin')).toBe(true)
    expect(isAllowedPaneUrl('https://mail.google.com/chat/')).toBe(true)
  })

  test('rejects look-alike and suffix-confusion hosts', () => {
    expect(isAllowedPaneUrl('https://evil-google.com/')).toBe(false)
    expect(isAllowedPaneUrl('https://google.com.evil.example/')).toBe(false)
    expect(isAllowedPaneUrl('https://notgoogle.com/')).toBe(false)
    expect(isAllowedPaneUrl('https://google.com.evil.example/google.com')).toBe(false)
    expect(isAllowedPaneUrl('https://xgoogle.com/')).toBe(false)
  })

  test('rejects userinfo tricks that hide a non-google host', () => {
    expect(isAllowedPaneUrl('https://accounts.google.com@evil.example/')).toBe(false)
    expect(isAllowedPaneUrl('https://evil.example/?next=accounts.google.com')).toBe(false)
  })

  test('rejects non-https schemes and garbage', () => {
    expect(isAllowedPaneUrl('http://google.com/')).toBe(false)
    expect(isAllowedPaneUrl('file:///etc/passwd')).toBe(false)
    expect(isAllowedPaneUrl('javascript:alert(1)')).toBe(false)
    expect(isAllowedPaneUrl('ftp://google.com/')).toBe(false)
    expect(isAllowedPaneUrl('not a url')).toBe(false)
    expect(isAllowedPaneUrl('')).toBe(false)
  })
})

describe('isMeetUrl', () => {
  test('matches only the meet.google.com host over https', () => {
    expect(isMeetUrl('https://meet.google.com/')).toBe(true)
    expect(isMeetUrl('https://meet.google.com/abc-defg-hij')).toBe(true)
    expect(isMeetUrl('https://MEET.Google.Com/abc-defg-hij')).toBe(true)
  })

  test('rejects other google hosts, look-alikes and userinfo tricks', () => {
    expect(isMeetUrl('https://chat.google.com/')).toBe(false)
    expect(isMeetUrl('https://calendar.google.com/')).toBe(false)
    expect(isMeetUrl('https://accounts.google.com/')).toBe(false)
    expect(isMeetUrl('https://google.com/')).toBe(false)
    expect(isMeetUrl('https://meet.google.com.evil.example/')).toBe(false)
    expect(isMeetUrl('https://notmeet.google.com/')).toBe(false)
    expect(isMeetUrl('https://meet.google.com@evil.example/')).toBe(false)
  })

  test('rejects non-https and garbage', () => {
    expect(isMeetUrl('http://meet.google.com/')).toBe(false)
    expect(isMeetUrl('not a url')).toBe(false)
    expect(isMeetUrl('')).toBe(false)
  })
})

describe('isMeetMeetingUrl', () => {
  test('matches a meet.google.com meeting-code room', () => {
    expect(isMeetMeetingUrl('https://meet.google.com/abc-defg-hij')).toBe(true)
    expect(isMeetMeetingUrl('https://MEET.google.com/abc-defg-hij')).toBe(true)
  })

  test('does not match the Meet home/app or malformed codes', () => {
    expect(isMeetMeetingUrl('https://meet.google.com/')).toBe(false)
    expect(isMeetMeetingUrl('https://meet.google.com/landing')).toBe(false)
    expect(isMeetMeetingUrl('https://meet.google.com/new')).toBe(false)
    expect(isMeetMeetingUrl('https://meet.google.com/abc')).toBe(false)
    expect(isMeetMeetingUrl('https://meet.google.com/abcd-efgh-ijkl')).toBe(false)
  })

  test('does not match other hosts or look-alikes', () => {
    expect(isMeetMeetingUrl('https://calendar.google.com/abc-defg-hij')).toBe(false)
    expect(isMeetMeetingUrl('https://meet.google.com.evil.example/abc-defg-hij')).toBe(false)
  })
})

describe('shouldBounceMeetExternal', () => {
  const meeting = 'https://meet.google.com/abc-defg-hij'
  const home = 'https://meet.google.com/'

  test('bounces a meeting join from any pane, including the Meet pane', () => {
    expect(shouldBounceMeetExternal('meet', 'strict', 'allow', meeting)).toBe(true)
    expect(shouldBounceMeetExternal('calendar', 'strict', 'allow', meeting)).toBe(true)
    expect(shouldBounceMeetExternal('chat', 'strict', 'allow', meeting)).toBe(true)
  })

  test('does not bounce the Meet home/app (it stays in the pane)', () => {
    expect(shouldBounceMeetExternal('meet', 'strict', 'allow', home)).toBe(false)
    expect(shouldBounceMeetExternal('calendar', 'strict', 'allow', home)).toBe(false)
  })

  test('never bounces mid-auth (a Google host may land a federated chain home)', () => {
    expect(shouldBounceMeetExternal('calendar', 'auth', 'allow', meeting)).toBe(false)
  })

  test('does not bounce non-Meet URLs or non-allow actions', () => {
    expect(shouldBounceMeetExternal('calendar', 'strict', 'allow', 'https://chat.google.com/')).toBe(false)
    expect(shouldBounceMeetExternal('calendar', 'strict', 'external', 'https://evil.example/')).toBe(false)
    expect(shouldBounceMeetExternal('calendar', 'strict', 'deny', meeting)).toBe(false)
  })

  test('does not bounce for auth popups (no pane)', () => {
    expect(shouldBounceMeetExternal(undefined, 'strict', 'allow', meeting)).toBe(false)
  })
})

describe('navDecision', () => {
  // Table: [state, url, expectedAction, expectedNextState]
  const cases: Array<['auth' | 'strict', string, 'allow' | 'external' | 'deny', 'auth' | 'strict']> = [
    // strict mode: Google hosts stay in-pane; accounts.google.com arms auth mode.
    ['strict', 'https://chat.google.com/', 'allow', 'strict'],
    ['strict', 'https://meet.google.com/abc', 'allow', 'strict'],
    ['strict', 'https://google.com/', 'allow', 'strict'],
    ['strict', 'https://mail.google.com/chat/', 'allow', 'strict'],
    ['strict', 'https://accounts.google.com/signin', 'allow', 'auth'],
    // strict mode: non-Google https and other schemes bounce to the browser.
    ['strict', 'https://login.microsoftonline.com/common/oauth2/authorize', 'external', 'strict'],
    ['strict', 'https://okta.example.com/app/sso', 'external', 'strict'],
    ['strict', 'http://google.com/', 'external', 'strict'],
    ['strict', 'file:///etc/passwd', 'external', 'strict'],
    ['strict', 'not a url', 'external', 'strict'],
    // auth mode: any https continues in-pane (federated IdP chains carry POST
    // continuations that must not be replayed as a bare GET externally).
    ['auth', 'https://login.microsoftonline.com/common/oauth2/authorize', 'allow', 'auth'],
    ['auth', 'https://adfs.contoso.com/adfs/ls/', 'allow', 'auth'],
    ['auth', 'https://okta.example.com/app/sso', 'allow', 'auth'],
    // auth mode: accounts.google.com keeps auth armed through the round-trip.
    ['auth', 'https://accounts.google.com/o/oauth2/v2/auth', 'allow', 'auth'],
    // auth mode: landing back on a non-accounts Google host disarms to strict.
    ['auth', 'https://chat.google.com/', 'allow', 'strict'],
    ['auth', 'https://meet.google.com/xyz', 'allow', 'strict'],
    // auth mode: non-https schemes are still blocked outright.
    ['auth', 'http://evil.example/', 'deny', 'auth'],
    ['auth', 'http://accounts.google.com/', 'deny', 'auth'],
    ['auth', 'file:///etc/passwd', 'deny', 'auth'],
    ['auth', 'javascript:alert(1)', 'deny', 'auth'],
    ['auth', 'not a url', 'deny', 'auth'],
  ]

  for (const [state, url, action, nextState] of cases) {
    test(`${state} + ${url} -> ${action}/${nextState}`, () => {
      expect(navDecision(state, url)).toEqual({ action, nextState })
    })
  }

  // Disarm cap: with armedAtExceeded the auth chain is no longer trusted and
  // every hop is evaluated under strict policy — foreign https goes external,
  // Google hosts behave exactly as strict (including re-arming on accounts).
  const expiredCases: Array<[string, 'allow' | 'external' | 'deny', 'auth' | 'strict']> = [
    ['https://login.microsoftonline.com/common/oauth2/authorize', 'external', 'strict'],
    ['https://okta.example.com/app/sso', 'external', 'strict'],
    ['https://chat.google.com/', 'allow', 'strict'],
    ['https://accounts.google.com/signin', 'allow', 'auth'], // strict policy re-arms
    ['http://evil.example/', 'external', 'strict'],
    ['file:///etc/passwd', 'external', 'strict'],
    ['not a url', 'external', 'strict'],
  ]
  for (const [url, action, nextState] of expiredCases) {
    test(`auth (expired) + ${url} -> ${action}/${nextState}`, () => {
      expect(navDecision('auth', url, true)).toEqual({ action, nextState })
    })
  }

  test('armedAtExceeded is a no-op outside auth mode and defaults to false', () => {
    expect(navDecision('strict', 'https://chat.google.com/', true)).toEqual({ action: 'allow', nextState: 'strict' })
    expect(navDecision('auth', 'https://okta.example.com/app/sso')).toEqual({ action: 'allow', nextState: 'auth' })
  })
})

describe('popupCompletion', () => {
  // An auth popup "completes" the sign-in exactly when its nav-guard state
  // transitions auth -> strict: navDecision disarms auth only when the popup
  // lands back on an allowed non-accounts Google host (sign-in finished). Any
  // other transition (staying armed, arming, or an already-strict hop) is not
  // a completion and must not tear the popup down or reload the parent pane.
  const cases: Array<['auth' | 'strict', 'auth' | 'strict', boolean]> = [
    ['auth', 'strict', true], // landed home: sign-in finished
    ['auth', 'auth', false], // still traversing the federated chain
    ['strict', 'auth', false], // arming the chain (accounts.google.com), not done
    ['strict', 'strict', false], // an ordinary in-pane Google hop
  ]
  for (const [prev, next, expected] of cases) {
    test(`${prev} -> ${next} => ${expected}`, () => {
      expect(popupCompletion(prev, next)).toBe(expected)
    })
  }
})

describe('permissionDecision', () => {
  const allow = (): boolean => true
  const deny = (): boolean => false

  test('media allowed only for meet.google.com', () => {
    expect(permissionDecision('media', 'meet.google.com', allow)).toBe(true)
    expect(permissionDecision('media', 'chat.google.com', allow)).toBe(false)
    expect(permissionDecision('media', 'mail.google.com', allow)).toBe(false)
    expect(permissionDecision('media', 'evil.example', allow)).toBe(false)
  })

  test('notifications allowed for chat/mail/calendar only when the gate is open', () => {
    expect(permissionDecision('notifications', 'chat.google.com', allow)).toBe(true)
    expect(permissionDecision('notifications', 'mail.google.com', allow)).toBe(true)
    expect(permissionDecision('notifications', 'calendar.google.com', allow)).toBe(true)
    expect(permissionDecision('notifications', 'meet.google.com', allow)).toBe(false)
    expect(permissionDecision('notifications', 'chat.google.com', deny)).toBe(false)
    expect(permissionDecision('notifications', 'mail.google.com', deny)).toBe(false)
    expect(permissionDecision('notifications', 'calendar.google.com', deny)).toBe(false)
  })

  test('media stays denied for calendar (only meet gets media)', () => {
    expect(permissionDecision('media', 'calendar.google.com', allow)).toBe(false)
  })

  test('every other permission is denied even for google hosts with the gate open', () => {
    expect(permissionDecision('geolocation', 'meet.google.com', allow)).toBe(false)
    expect(permissionDecision('midi', 'chat.google.com', allow)).toBe(false)
    expect(permissionDecision('openExternal', 'google.com', allow)).toBe(false)
    expect(permissionDecision('clipboard-read', 'mail.google.com', allow)).toBe(false)
  })

  test('host matching is case-insensitive', () => {
    expect(permissionDecision('media', 'Meet.Google.Com', allow)).toBe(true)
    expect(permissionDecision('notifications', 'CHAT.google.com', allow)).toBe(true)
  })
})
