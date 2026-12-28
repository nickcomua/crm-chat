import { afterEach, beforeEach, expect, test, vi } from 'vitest'

import { openOnScreen } from './onScreenVideo'

// The page's word on whether the video is on the screen.
let say: (...on: ReadonlyArray<boolean>) => void = () => undefined
let watching = false

beforeEach(() => {
  vi.useFakeTimers()
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      constructor(told: (entries: ReadonlyArray<object>) => void) {
        say = (...on) => told(on.map(isIntersecting => ({ isIntersecting })))
      }
      observe() {
        watching = true
      }
      disconnect() {
        watching = false
      }
    },
  )
})

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

const SRC = 'blob:a-gif'

test('a video gets its file once it has been on the screen for a moment', () => {
  const video = document.createElement('video')
  openOnScreen(video, SRC)
  vi.advanceTimersByTime(10_000)
  expect(video.hasAttribute('src')).toBe(false)
  say(true)
  expect(video.hasAttribute('src')).toBe(false)
  vi.advanceTimersByTime(1_000)
  expect(video.getAttribute('src')).toBe(SRC)
  expect(watching).toBe(false)
})

test('a video that a scroll takes past the screen opens no player', () => {
  const video = document.createElement('video')
  openOnScreen(video, SRC)
  say(true)
  vi.advanceTimersByTime(50)
  say(false)
  vi.advanceTimersByTime(10_000)
  expect(video.hasAttribute('src')).toBe(false)
  // A busy page hears of both at once: where it is now is the last.
  say(true, false)
  vi.advanceTimersByTime(10_000)
  expect(video.hasAttribute('src')).toBe(false)
  // It is still watched, and opens when it comes back to stay.
  say(false, true)
  vi.advanceTimersByTime(1_000)
  expect(video.getAttribute('src')).toBe(SRC)
})

test('a video that leaves the page before then opens no player', () => {
  const video = document.createElement('video')
  const stop = openOnScreen(video, SRC)
  say(true)
  stop()
  vi.advanceTimersByTime(10_000)
  expect(video.hasAttribute('src')).toBe(false)
  expect(watching).toBe(false)
})
