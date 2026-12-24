import { afterEach, beforeEach, expect, test, vi } from 'vitest'

import {
  ASIDE_FOR_MS,
  ASIDE_LIMIT,
  NUDGE_AFTER_MS,
  NUDGE_AFTER_SEEK_MS,
  STUCK_AFTER_MS,
  apartFromPage,
  changesOf,
  endBeside,
  keepMoving,
  letGo,
  letGoOfAll,
  opened,
  watchOpenings,
} from './mediaOpening'

const video = (src = 'blob:clip') => {
  const element = document.createElement('video')
  element.setAttribute('src', src)
  const state: {
    readyState: number
    networkState: number
    error: object | null
  } = { readyState: 0, networkState: 2, error: null }
  Object.defineProperty(element, 'error', { get: () => state.error })
  Object.defineProperty(element, 'readyState', { get: () => state.readyState })
  Object.defineProperty(element, 'networkState', {
    get: () => state.networkState,
  })
  const load = vi.spyOn(element, 'load').mockImplementation(() => {})
  vi.spyOn(element, 'pause').mockImplementation(() => {})
  const says = (event: string) => element.dispatchEvent(new Event(event))
  const fails = () => {
    state.networkState = 3
    state.error = { code: 4 }
    says('error')
  }
  return { element, state, load, says, fails }
}

beforeEach(() => {
  vi.useFakeTimers()
})
afterEach(() => {
  vi.useRealTimers()
})

test('a file is open, or not, by its events alone', async () => {
  const slow = video()
  const open = opened(slow.element, 'loadeddata')
  vi.advanceTimersByTime(600_000)
  slow.says('loadeddata')
  await expect(open).resolves.toBeUndefined()
  const broken = video()
  const failed = opened(broken.element, 'loadedmetadata')
  broken.says('error')
  await expect(failed).rejects.toThrow('did not open')
  // Loading it again would close it.
  expect(broken.load).not.toHaveBeenCalled()
  expect(slow.load).not.toHaveBeenCalled()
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
  // However long it takes, and only once.
  const stuck = video()
  letGo(stuck.element, true)
  letGo(stuck.element, true)
  vi.advanceTimersByTime(600_000)
  expect(stuck.load).not.toHaveBeenCalled()
  // Its error is not the end of it: the player may still be at work.
  stuck.fails()
  letGo(stuck.element, true)
  vi.advanceTimersByTime(ASIDE_FOR_MS - 1)
  expect(stuck.load).not.toHaveBeenCalled()
  vi.advanceTimersByTime(1)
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

test('a file whose loading has not begun is let go of later too, and one that failed a while after', () => {
  const { element, state, load, says } = video()
  state.networkState = 3
  letGo(element, true)
  expect(load).not.toHaveBeenCalled()
  state.networkState = 2
  state.readyState = 2
  says('loadeddata')
  expect(load).toHaveBeenCalledOnce()
  const failed = video()
  failed.fails()
  letGo(failed.element, true)
  expect(failed.load).not.toHaveBeenCalled()
  vi.advanceTimersByTime(ASIDE_FOR_MS)
  expect(failed.load).toHaveBeenCalledOnce()
})

test('past the limit only files that have waited long are closed, the oldest first', () => {
  const old = Array.from({ length: ASIDE_LIMIT }, () => video())
  for (const { element } of old) {
    letGo(element, true)
  }
  // Many at once: none of them is closed.
  const young = [video(), video()]
  for (const { element } of young) {
    letGo(element, true)
  }
  const closed = () =>
    [...old, ...young].map(({ load }) => load.mock.calls.length)
  expect(closed().every(times => times === 0)).toBe(true)
  vi.advanceTimersByTime(ASIDE_FOR_MS)
  const last = video()
  letGo(last.element, true)
  expect(closed().slice(0, 4)).toEqual([1, 1, 1, 0])
  expect(last.load).not.toHaveBeenCalled()
  for (const { state, says } of [...old, ...young, last]) {
    state.readyState = 2
    says('loadeddata')
  }
  expect(closed().every(times => times === 1)).toBe(true)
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

const inPage = () => {
  const own = video()
  own.element.toggleAttribute('autoplay', true)
  own.element.volume = 0.5
  document.body.append(own.element)
  watchOpenings(document, true)
  own.says('loadstart')
  const others = () =>
    [...document.querySelectorAll('video')].filter(one => one !== own.element)
  return { ...own, others }
}

test('a video of the page that takes long is opened beside itself, and the first to open is shown', () => {
  const { element, load, says, state, others } = inPage()
  vi.spyOn(HTMLMediaElement.prototype, 'play').mockResolvedValue(undefined)
  vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(() => {})
  vi.spyOn(HTMLMediaElement.prototype, 'load').mockImplementation(() => {})
  vi.advanceTimersByTime(STUCK_AFTER_MS - 1)
  expect(others()).toEqual([])
  vi.advanceTimersByTime(1)
  const [second] = others()
  expect(second?.hasAttribute('data-aside')).toBe(true)
  expect(second?.volume).toBe(0)
  expect(element.hasAttribute('data-aside')).toBe(false)
  let told: unknown
  element.addEventListener('crmstandsin', event => {
    told = event instanceof CustomEvent ? event.detail : undefined
  })
  second?.dispatchEvent(new Event('loadedmetadata'))
  expect(told).toBe(second)
  expect(second?.hasAttribute('data-aside')).toBe(false)
  expect(second?.volume).toBe(0.5)
  expect(second?.play).toHaveBeenCalled()
  // The stuck one is out of sight, and closed only once it has settled.
  expect(element.hasAttribute('data-aside')).toBe(true)
  expect(load).not.toHaveBeenCalled()
  state.readyState = 2
  says('loadeddata')
  expect(load).toHaveBeenCalledOnce()
  // No third, and none is left behind.
  vi.advanceTimersByTime(STUCK_AFTER_MS * 5)
  expect(others()).toEqual([second])
  element.remove()
  endBeside(element)
  expect(others()).toEqual([])
  vi.restoreAllMocks()
})

test('a video of the page that was only slow stays, and what was opened beside it goes', () => {
  const { element, load, says, state, others } = inPage()
  vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(() => {})
  vi.spyOn(HTMLMediaElement.prototype, 'load').mockImplementation(() => {})
  vi.advanceTimersByTime(STUCK_AFTER_MS * 5)
  expect(others()).toHaveLength(2)
  state.readyState = 2
  says('loadedmetadata')
  expect(others()).toEqual([])
  expect(element.hasAttribute('data-aside')).toBe(false)
  expect(load).not.toHaveBeenCalled()
  element.remove()
  vi.restoreAllMocks()
})

test('a video of the page that fails is not loaded again: another is opened beside it at once', () => {
  const { element, load, fails, others } = inPage()
  const loads = vi
    .spyOn(HTMLMediaElement.prototype, 'load')
    .mockImplementation(() => {})
  fails()
  expect(others()).toHaveLength(1)
  others()[0]?.dispatchEvent(new Event('error'))
  expect(others()).toHaveLength(1)
  others()[0]?.dispatchEvent(new Event('error'))
  // Three in all.
  expect(others()).toEqual([])
  expect(load).not.toHaveBeenCalled()
  element.remove()
  endBeside(element)
  loads.mockRestore()
})

test('a change after a file failed is made to a new element', () => {
  const { element, load, fails } = video()
  const fresh = video()
  const changing = changesOf(element, () => fresh.element, true)
  fails()
  let made = 0
  changing.make(() => void (made += 1))
  expect(made).toBe(1)
  expect(load).not.toHaveBeenCalled()
  expect(changing.waits()).toBe(false)
  vi.advanceTimersByTime(ASIDE_FOR_MS)
  expect(load).toHaveBeenCalledOnce()
})

test('a change while a file opens waits until it is open in WebKitGTK, and only the last is made', () => {
  const made: Array<string> = []
  const { element, state, load, says } = video()
  const fresh = video()
  const changing = changesOf(element, () => fresh.element, true)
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
  // Stuck: after a while to a new element, and this one is not closed.
  state.readyState = 0
  changing.make(() => made.push('fifth'))
  vi.advanceTimersByTime(STUCK_AFTER_MS)
  expect(made).toEqual(['third', 'fourth', 'fifth'])
  expect(load).not.toHaveBeenCalled()
  expect(element.volume).toBe(0)
  expect(fresh.element.volume).toBe(1)
  // Done with: not at all.
  changing.make(() => made.push('sixth'))
  changing.drop()
  vi.advanceTimersByTime(STUCK_AFTER_MS)
  expect(made).toHaveLength(3)
  // Another browser: at once.
  const other = video().element
  changesOf(other, () => other, false).make(() => made.push('elsewhere'))
  expect(made).toHaveLength(4)
})
