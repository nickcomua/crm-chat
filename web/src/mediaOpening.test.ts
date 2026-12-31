import { afterEach, beforeEach, expect, test, vi } from 'vitest'

import {
  ASIDE_FOR_MS,
  ASIDE_LIMIT,
  NUDGE_AFTER_MS,
  NUDGE_AFTER_SEEK_MS,
  NUDGE_STREAM_AFTER_MS,
  PAUSED_FOR_MS,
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
  vi.advanceTimersByTime(ASIDE_FOR_MS * 10)
  expect(stuck.load).not.toHaveBeenCalled()
  // Open already, or another browser: at once.
  const open = video()
  open.state.readyState = 4
  letGo(open.element, true)
  expect(open.load).toHaveBeenCalledOnce()
  const elsewhere = video()
  letGo(elsewhere.element, false)
  expect(elsewhere.load).toHaveBeenCalledOnce()
})

test('a file whose loading has not begun is let go of later too, and one that failed is kept', () => {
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
  vi.advanceTimersByTime(ASIDE_FOR_MS * 10)
  expect(failed.load).not.toHaveBeenCalled()
  // Nor is the page's end put off for it.
  expect(letGoOfAll(document.createElement('div'), true)).toBe(0)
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

/** A video that plays, what it was told since last asked, and whether its
 *  own page heard of a pause. */
const playing = (time: number, src = 'http://127.0.0.1:4000/clip') => {
  const { element, state } = video(src)
  state.readyState = 4
  const at = { time, paused: false, told: 0 }
  const orders: Array<string> = []
  Object.defineProperty(element, 'paused', { get: () => at.paused })
  Object.defineProperty(element, 'currentTime', {
    get: () => at.time,
    set: (to: number) => {
      at.time = to
      orders.push('seek')
    },
  })
  vi.spyOn(element, 'pause').mockImplementation(() => {
    at.paused = true
    orders.push('pause')
    element.dispatchEvent(new Event('pause'))
  })
  vi.spyOn(element, 'play').mockImplementation(() => {
    at.paused = false
    orders.push('play')
    return Promise.resolve()
  })
  element.addEventListener('pause', () => {
    at.told += 1
  })
  const moves = () => {
    for (let step = 0; step < 4; step++) {
      at.time += 0.5
      vi.advanceTimersByTime(500)
    }
  }
  vi.spyOn(element, 'load').mockImplementation(() => {
    at.paused = true
    at.time = 0
    orders.push('load')
  })
  /** What there is of the file, of its 60 s. */
  const has = (until: number) => {
    Object.defineProperty(element, 'duration', { get: () => 60 })
    Object.defineProperty(element, 'buffered', {
      get: () => ({ length: 1, start: () => 0, end: () => until }),
    })
  }
  return { element, state, at, moves, has, orders: () => orders.splice(0) }
}

test('a file that stands still is paused and played again, unknown to its page, in WebKitGTK', () => {
  const { element, at, moves, orders } = playing(0)
  keepMoving(element, true)
  keepMoving(element, true)
  vi.advanceTimersByTime(NUDGE_AFTER_SEEK_MS - 500)
  expect(orders()).toEqual([])
  vi.advanceTimersByTime(500)
  expect(orders()).toEqual(['pause'])
  vi.advanceTimersByTime(PAUSED_FOR_MS)
  expect(orders()).toEqual(['play'])
  // It moved a little and stopped: it is opened again where it was. Then
  // less often, but not ever less.
  at.time += 0.02
  vi.advanceTimersByTime(NUDGE_AFTER_SEEK_MS)
  expect(orders()).toEqual([])
  vi.advanceTimersByTime(NUDGE_AFTER_SEEK_MS + 1000)
  expect(orders()).toEqual(['load', 'seek', 'play'])
  expect(at.time).toBe(0.02)
  vi.advanceTimersByTime(NUDGE_AFTER_SEEK_MS)
  expect(orders()).toEqual([])
  vi.advanceTimersByTime(NUDGE_AFTER_SEEK_MS * 40)
  const many = orders()
  expect(many.filter(one => one === 'play').length).toBeGreaterThan(8)
  expect(at.told).toBe(0)
  at.paused = false
  moves()
  orders()
  // The user's own pause is told of, and it stays paused.
  element.pause()
  expect(at.told).toBe(1)
  vi.advanceTimersByTime(NUDGE_AFTER_SEEK_MS * 8)
  expect(orders()).toEqual(['pause'])
})

test('a file is not played again in other browsers, nor while it moves', () => {
  const other = playing(0)
  keepMoving(other.element, false)
  vi.advanceTimersByTime(NUDGE_AFTER_SEEK_MS * 8)
  expect(other.orders()).toEqual([])
  const own = playing(3, 'blob:clip')
  keepMoving(own.element, true)
  own.moves()
  own.moves()
  expect(own.orders()).toEqual([])
  vi.advanceTimersByTime(NUDGE_AFTER_MS + 1000)
  expect(own.orders()).toEqual(['pause', 'play'])
})

test('a file that waits for data though it has all of it is opened again where it was in WebKitGTK', () => {
  const { element, state, at, has, orders } = playing(0.28)
  element.playbackRate = 1.5
  state.readyState = 3
  has(60)
  keepMoving(element, true)
  vi.advanceTimersByTime(NUDGE_AFTER_SEEK_MS)
  expect(orders()).toEqual(['load', 'seek', 'play'])
  expect(at).toMatchObject({ time: 0.28, paused: false, told: 0 })
  expect(element.playbackRate).toBe(1.5)
  // The new player has longer to start.
  vi.advanceTimersByTime(NUDGE_AFTER_SEEK_MS + 1000)
  expect(orders()).toEqual([])
})

test('a file still coming is not opened again while it waits for more', () => {
  const { element, state, has, orders } = playing(
    12,
    'http://127.0.0.1:4000/secret/play/a',
  )
  state.readyState = 2
  has(12)
  keepMoving(element, true)
  vi.advanceTimersByTime(NUDGE_STREAM_AFTER_MS * 10)
  const all = orders()
  expect(all).toContain('play')
  expect(all).not.toContain('load')
})

test('a file closed while it is paused to be played again stays closed', () => {
  const { element, orders } = playing(0)
  keepMoving(element, true)
  vi.advanceTimersByTime(NUDGE_AFTER_SEEK_MS)
  expect(orders()).toEqual(['pause'])
  letGo(element, true)
  vi.advanceTimersByTime(NUDGE_AFTER_SEEK_MS * 8)
  expect(orders()).not.toContain('play')
})

test('a file is given longer after its start and after a seek, before it is nudged in WebKitGTK', () => {
  const { element, at, moves, orders } = playing(0)
  keepMoving(element, true)
  moves()
  // Sought on, and back.
  for (const to of [40, 10]) {
    at.time = to
    vi.advanceTimersByTime(500)
    vi.advanceTimersByTime(NUDGE_AFTER_SEEK_MS - 500)
    expect(orders()).toEqual([])
    vi.advanceTimersByTime(1000)
    expect(orders()).toEqual(['pause', 'play'])
    moves()
  }
  // It played, and stopped.
  vi.advanceTimersByTime(NUDGE_AFTER_MS + 500)
  expect(orders()).toEqual(['pause', 'play'])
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
  expect(load).not.toHaveBeenCalled()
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
