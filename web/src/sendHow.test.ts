import { expect, test } from 'vitest'

import {
  howFields,
  offeredFor,
  plainHow,
  settledHow,
  timerFrom,
  timersOf,
} from './sendHow'

const all = { asFile: true, covered: true, once: true, timer: true }
const none = { asFile: false, covered: false, once: false, timer: false }

test('only photos and videos have choices, and timers only in a private chat', () => {
  expect(offeredFor(['picture', 'video'], all, true)).toEqual(all)
  expect(offeredFor(['file', 'music'], all, true)).toEqual(none)
  expect(offeredFor(['picture', 'file'], all, true)).toEqual({
    ...all,
    once: false,
    timer: false,
  })
  expect(offeredFor(['picture'], all, false)).toEqual({
    ...all,
    once: false,
    timer: false,
  })
  expect(offeredFor(['picture'], none, true)).toEqual(none)
})

test('a file is never covered or timed, and only what is offered is asked', () => {
  const how = { asFile: true, covered: true, timer: 5 } as const
  expect(settledHow(how, all)).toEqual({ ...plainHow, asFile: true })
  expect(settledHow({ ...how, asFile: false }, all)).toEqual({
    asFile: false,
    covered: true,
    timer: 5,
  })
  expect(settledHow(how, none)).toEqual(plainHow)
  // WhatsApp: once, but no seconds.
  const once = { ...none, once: true }
  expect(settledHow({ ...plainHow, timer: 0 }, once).timer).toBe(0)
  expect(settledHow({ ...plainHow, timer: 5 }, once).timer).toBe('')
  expect(timersOf(once).map(timer => timer.value)).toEqual(['', 0])
  expect(timersOf(none)).toEqual([])
})

test('a timer is read from the select and written into the upload', () => {
  expect(['', '0', '10', '7'].map(timerFrom)).toEqual(['', 0, 10, ''])
  expect(howFields({ covered: true, timer: 0 })).toEqual({
    spoiler: true,
    selfDestruct: 0,
  })
  expect(howFields({ covered: false })).toEqual({})
})
