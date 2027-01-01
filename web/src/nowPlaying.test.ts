import { expect, test } from 'vitest'

import { buttonFrom, worthTelling } from './nowPlaying'

const playing = {
  title: 'Song',
  artist: 'Singer',
  cover: '',
  playing: true,
  time: 10,
  duration: 100,
  rate: 1,
  previous: false,
  next: true,
}

test('the system is told of changes, not of time passing', () => {
  const told = { playing, at: 1_000 }
  expect(worthTelling(undefined, playing, 0)).toBe(true)
  expect(worthTelling(told, { ...playing, time: 15 }, 6_000)).toBe(false)
  // A seek, a pause and another song.
  expect(worthTelling(told, { ...playing, time: 60 }, 6_000)).toBe(true)
  expect(worthTelling(told, { ...playing, playing: false }, 1_000)).toBe(true)
  expect(worthTelling(told, { ...playing, title: 'B' }, 1_000)).toBe(true)
  // Paused: time stands still.
  const paused = { playing: { ...playing, playing: false }, at: 0 }
  expect(worthTelling(paused, { ...playing, playing: false }, 60_000)).toBe(
    false,
  )
})

test("the app's buttons, and nothing else, are taken", () => {
  expect(buttonFrom({ action: 'next' })).toEqual({ action: 'next' })
  expect(buttonFrom({ action: 'seek', to: 3 })).toEqual({
    action: 'seek',
    to: 3,
  })
  expect(buttonFrom({ action: 'seek' })).toBeUndefined()
  expect(buttonFrom({ action: 'eject' })).toBeUndefined()
  expect(buttonFrom('play')).toBeUndefined()
})
