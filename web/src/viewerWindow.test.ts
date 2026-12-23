import { beforeEach, expect, test, vi } from 'vitest'

import {
  fullScreenOf,
  setVolume,
  smallWindowOf,
  storeVolume,
  storedVolume,
} from './viewerWindow'

beforeEach(() => {
  localStorage.clear()
  Reflect.deleteProperty(globalThis, 'CrmAndroid')
})

test('the volume is kept for the next video, silence is not', () => {
  expect(storedVolume()).toBe(1)
  storeVolume(0.4)
  storeVolume(0)
  expect(storedVolume()).toBe(0.4)
  localStorage.setItem('crm-chat.video-volume', 'loud')
  expect(storedVolume()).toBe(1)
})

test('turning the volume up ends the silence', () => {
  const video = { muted: true, volume: 0 }
  setVolume(video, 0.5)
  expect(video).toEqual({ muted: false, volume: 0.5 })
  setVolume(video, 3)
  expect(video.volume).toBe(1)
})

test('the phone hides its own bars, and has them back at the end', () => {
  const fullScreen = vi.fn()
  Reflect.set(globalThis, 'CrmAndroid', { fullScreen })
  const changed = vi.fn()
  const screen = fullScreenOf(document.createElement('div'), changed)
  screen?.toggle()
  expect(screen?.isFull()).toBe(true)
  screen?.dispose()
  screen?.dispose()
  expect(fullScreen.mock.calls).toEqual([[true], [false]])
  expect(changed.mock.calls).toEqual([[true], [false]])
})

test('no small window is offered where the browser has none', () => {
  expect(smallWindowOf(document.createElement('video'))).toBeUndefined()
})
