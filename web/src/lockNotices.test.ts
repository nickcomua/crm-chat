import * as Option from 'effect/Option'
import { afterEach, expect, test, vi } from 'vitest'

import { lockStateOf } from './appLock'
import { hidesWords } from './lockNotices'
import { tellLockState } from './lockTold'
// main.ts first: the page's modules import each other.
import { initialModel } from './main'

const stored = {
  salt: 's',
  hash: 'h',
  recovery: 'r',
  rounds: 1,
  idle: 5,
  fingerprint: false,
  wrong: 0,
  waitUntil: 0,
}

afterEach(() => vi.unstubAllGlobals())

test('words are hidden while locked, and without a page', () => {
  const state = { hides: true, locked: false, idle: 5 }
  expect(hidesWords(Option.none(), 0)).toBe(false)
  expect(hidesWords(Option.some(state), 1)).toBe(false)
  expect(hidesWords(Option.some(state), 0)).toBe(true)
  expect(hidesWords(Option.some({ ...state, locked: true }), 1)).toBe(true)
  expect(hidesWords(Option.some({ ...state, hides: false }), 0)).toBe(false)
})

test('a lock hides them unless the person says otherwise', () => {
  const none = initialModel.appLock
  expect(lockStateOf(none).hides).toBe(false)
  const lock = { ...none, stored: Option.some(stored), locked: true }
  expect(lockStateOf(lock)).toEqual({ hides: true, locked: true, idle: 5 })
  expect(
    lockStateOf({
      ...lock,
      stored: Option.some({ ...stored, showWords: true }),
    }).hides,
  ).toBe(false)
  // One that cannot be read says nothing about it: hidden.
  expect(lockStateOf({ ...none, broken: true, locked: true }).hides).toBe(true)
})

test('the Android app is told', async () => {
  const lockState = vi.fn()
  vi.stubGlobal('CrmAndroid', { lockState })
  await tellLockState({ hides: true, locked: true, idle: 0 })
  expect(lockState).toHaveBeenCalledWith(true, true, 0)
})
