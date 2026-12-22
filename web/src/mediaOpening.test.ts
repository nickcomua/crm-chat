import { afterEach, beforeEach, expect, test, vi } from 'vitest'

import {
  NUDGE_AFTER_MS,
  NUDGE_AFTER_SEEK_MS,
  SETTLED_AFTER_MS,
  STUCK_AFTER_MS,
  apartFromPage,
  changesOf,
  keepMoving,
  letGo,
  letGoOfAll,
  opened,
  watchOpenings,
} from './mediaOpening'

const video = (src = 'blob:clip') => {
  const element = document.createElement('video')
  element.setAttribute('src', src)
  const state = { readyState: 0, networkState: 2 }
  Object.defineProperty(element, 'readyState', { get: () => state.readyState })
  Object.defineProperty(element, 'networkState', {
    get: () => state.networkState,
  })
  const load = vi.spyOn(element, 'load').mockImplementation(() => {})
  vi.spyOn(element, 'pause').mockImplementation(() => {})
  const says = (event: string) => element.dispatchEvent(new Event(event))
  return { element, state, load, says }
}

beforeEach(() => {
  vi.useFakeTimers()
})
afterEach(() => {
  vi.useRealTimers()
})

test('a file that fails or gets stuck in WebKitGTK is opened again', async () => {
  const { element, state, load, says } = video()
  const open = opened(element, 'loadeddata', true)
  says('error')
  expect(load).toHaveBeenCalledTimes(1)
  vi.advanceTimersByTime(STUCK_AFTER_MS)
  expect(load).toHaveBeenCalledTimes(2)
  state.readyState = 3
  says('loadeddata')
  await expect(open).resolves.toBeUndefined()
  vi.advanceTimersByTime(STUCK_AFTER_MS * 3)
  expect(load).toHaveBeenCalledTimes(2)
})

test('a file that never opens is given up', async () => {
  const { element, load, says } = video()
  const open = opened(element, 'loadedmetadata', true)
  says('error')
  says('error')
  says('error')
  await expect(open).rejects.toThrow('did not open')
  expect(load).toHaveBeenCalledTimes(2)
})

test('other browsers, and files served to the page, open once', async () => {
  for (const [src, webKitGtk] of [
    ['blob:clip', false],
    ['http://127.0.0.1:4000/clip', true],
  ] as const) {
    const { element, load, says } = video(src)
    const open = opened(element, 'loadedmetadata', webKitGtk)
    vi.advanceTimersByTime(STUCK_AFTER_MS * 2)
    says('error')
    await expect(open).rejects.toThrow('did not open')
    expect(load).not.toHaveBeenCalled()
  }
})

test('a file still opening is let go of once it is open in WebKitGTK', () => {
  const opening = video()
  letGo(opening.element, true)
  expect(opening.load).not.toHaveBeenCalled()
  // Its tracks known, but not its first data yet.
  opening.state.readyState = 1
  opening.says('loadedmetadata')
  expect(opening.load).not.toHaveBeenCalled()
  opening.state.readyState = 2
  opening.says('loadeddata')
  expect(opening.load).toHaveBeenCalledOnce()
  expect(opening.element.hasAttribute('src')).toBe(false)
  // Stuck: after a while anyway, and only once.
  const stuck = video()
  letGo(stuck.element, true)
  letGo(stuck.element, true)
  vi.advanceTimersByTime(SETTLED_AFTER_MS)
  stuck.says('error')
  expect(stuck.load).toHaveBeenCalledOnce()
  // Open already, or another browser: at once.
  const open = video()
  open.state.readyState = 4
  letGo(open.element, true)
  expect(open.load).toHaveBeenCalledOnce()
  const elsewhere = video()
  letGo(elsewhere.element, false)
  expect(elsewhere.load).toHaveBeenCalledOnce()
})

test('every video of a page about to close is let go of, and those still opening are counted', () => {
  const page = document.createElement('div')
  const opening = video()
  const open = video()
  open.state.readyState = 4
  page.append(opening.element, open.element, document.createElement('video'))
  expect(letGoOfAll(page, true)).toBe(1)
  expect(open.load).toHaveBeenCalledOnce()
  expect(opening.load).not.toHaveBeenCalled()
  expect(letGoOfAll(page, true)).toBe(1)
  opening.state.readyState = 2
  opening.says('loadeddata')
  expect(opening.load).toHaveBeenCalledOnce()
  expect(letGoOfAll(page, true)).toBe(0)
  expect(open.load).toHaveBeenCalledOnce()
})

test('a video found settled when the page asks again is closed once and no longer counted', () => {
  const page = document.createElement('div')
  const { element, state, load, says } = video()
  page.append(element)
  expect(letGoOfAll(page, true)).toBe(1)
  // Its data is here, and the page has not been told yet.
  state.readyState = 2
  expect(letGoOfAll(page, true)).toBe(0)
  says('loadeddata')
  expect(load).toHaveBeenCalledOnce()
})

test('a sound played outside the page is let go of with the page, once', () => {
  const { element, state, load, says } = video()
  apartFromPage(element)
  const page = document.createElement('div')
  expect(letGoOfAll(page, true)).toBe(1)
  state.readyState = 2
  says('loadeddata')
  expect(load).toHaveBeenCalledOnce()
  expect(letGoOfAll(page, true)).toBe(0)
  expect(load).toHaveBeenCalledOnce()
})

test('a file that seeks is let go of once the seek is done in WebKitGTK', () => {
  const { element, state, load, says } = video()
  state.readyState = 4
  let seeking = true
  Object.defineProperty(element, 'seeking', { get: () => seeking })
  letGo(element, true)
  says('loadeddata')
  expect(load).not.toHaveBeenCalled()
  seeking = false
  says('seeked')
  expect(load).toHaveBeenCalledOnce()
})

test('a file that stands still while it plays is nudged in WebKitGTK', () => {
  const nudgesOf = (src: string, webKitGtk: boolean) => {
    const { element, state } = video(src)
    state.readyState = 2
    let paused = false
    const at = { time: 3, nudges: 0 }
    Object.defineProperty(element, 'paused', { get: () => paused })
    Object.defineProperty(element, 'currentTime', {
      get: () => at.time,
      set: (time: number) => {
        at.time = time
        at.nudges += 1
      },
    })
    keepMoving(element, webKitGtk)
    keepMoving(element, webKitGtk)
    // It moves.
    for (let step = 0; step < 10; step++) {
      vi.advanceTimersByTime(500)
      at.time += 0.5
    }
    expect(at.nudges).toBe(0)
    vi.advanceTimersByTime(NUDGE_AFTER_MS + 1000)
    const { nudges } = at
    // Not again as soon: it may only be slow.
    vi.advanceTimersByTime(NUDGE_AFTER_MS)
    expect(at.nudges).toBe(nudges)
    paused = true
    vi.advanceTimersByTime(NUDGE_AFTER_MS * 4)
    expect(at.nudges).toBe(nudges)
    return nudges
  }
  expect(nudgesOf('http://127.0.0.1:4000/clip', true)).toBe(1)
  expect(nudgesOf('http://127.0.0.1:4000/clip', false)).toBe(0)
  expect(nudgesOf('blob:clip', true)).toBe(1)
})

test('a file is given longer after its start and after a seek, before it is nudged in WebKitGTK', () => {
  const { element, state } = video('http://127.0.0.1:4000/clip')
  state.readyState = 4
  const at = { time: 0, nudges: 0 }
  Object.defineProperty(element, 'paused', { get: () => false })
  Object.defineProperty(element, 'currentTime', {
    get: () => at.time,
    set: (time: number) => {
      at.time = time
      at.nudges += 1
    },
  })
  const plays = () => {
    for (let step = 0; step < 4; step++) {
      at.time += 0.5
      vi.advanceTimersByTime(500)
    }
  }
  keepMoving(element, true)
  vi.advanceTimersByTime(NUDGE_AFTER_SEEK_MS - 500)
  expect(at.nudges).toBe(0)
  vi.advanceTimersByTime(1000)
  expect(at.nudges).toBe(1)
  plays()
  // Sought on, and back.
  for (const [to, nudges] of [
    [40, 1],
    [10, 2],
  ] as const) {
    at.time = to
    vi.advanceTimersByTime(500)
    vi.advanceTimersByTime(NUDGE_AFTER_SEEK_MS - 500)
    expect(at.nudges).toBe(nudges)
    vi.advanceTimersByTime(1000)
    expect(at.nudges).toBe(nudges + 1)
    plays()
  }
  // It played, and stopped.
  vi.advanceTimersByTime(NUDGE_AFTER_MS + 500)
  expect(at.nudges).toBe(4)
})

test("the page's own videos are watched in WebKitGTK", () => {
  const { element, load, says } = video()
  document.body.append(element)
  watchOpenings(document, true)
  says('loadstart')
  says('loadstart')
  says('error')
  expect(load).toHaveBeenCalledOnce()
  element.remove()
})

test('a change while a file opens waits until it is open in WebKitGTK, and only the last is made', () => {
  const made: Array<string> = []
  const { element, state, says } = video()
  const changing = changesOf(element, true)
  changing.make(() => made.push('second'))
  changing.make(() => made.push('third'))
  expect(made).toEqual([])
  expect(changing.waits()).toBe(true)
  expect(element.volume).toBe(0)
  state.readyState = 2
  says('loadeddata')
  says('loadeddata')
  expect(made).toEqual(['third'])
  expect(changing.waits()).toBe(false)
  expect(element.volume).toBe(1)
  // Open: at once.
  changing.make(() => made.push('fourth'))
  expect(made).toEqual(['third', 'fourth'])
  // Stuck: after a while anyway.
  state.readyState = 0
  changing.make(() => made.push('fifth'))
  vi.advanceTimersByTime(STUCK_AFTER_MS)
  expect(made).toEqual(['third', 'fourth', 'fifth'])
  // Done with: not at all.
  changing.make(() => made.push('sixth'))
  changing.drop()
  vi.advanceTimersByTime(STUCK_AFTER_MS)
  expect(made).toHaveLength(3)
  // Another browser: at once.
  changesOf(video().element, false).make(() => made.push('elsewhere'))
  expect(made).toHaveLength(4)
})
