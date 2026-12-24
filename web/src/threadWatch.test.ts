import { afterEach, beforeEach, expect, test, vi } from 'vitest'

import { standsUndrawn, watchThread } from './threadWatch'

const ROW = 40
const HEIGHT = 400
/** Rows drawn on either side of the screen. */
const AHEAD = 5

/**
 * A thread as Effect's virtual list draws it: the rows around the place it
 * last heard of, which each scroll tells it, unless it misses that one.
 */
const thread = (count: number) => {
  const scroller = document.createElement('div')
  let rows = count
  let top = 0
  let heard = 0
  let missing = 0
  const asked: Array<number> = []
  const at = (y: number, height: number) =>
    ({ top: y, bottom: y + height, height }) as DOMRect
  const draw = () => {
    const from = Math.max(0, Math.floor(heard / ROW) - AHEAD)
    const to = Math.min(rows, Math.ceil((heard + HEIGHT) / ROW) + AHEAD)
    scroller.replaceChildren(
      ...Array.from({ length: to - from }, (_, place) => {
        const index = from + place
        const row = document.createElement('div')
        row.setAttribute('data-virtual-list-item', '')
        row.dataset['index'] = String(index)
        // Counted from the end: older rows leave a row's key as it is.
        row.dataset['key'] = String(rows - index)
        row.setAttribute('aria-posinset', String(index + 1))
        row.setAttribute('aria-setsize', String(rows))
        row.getBoundingClientRect = () => at(index * ROW - top, ROW)
        return row
      }),
    )
  }
  scroller.getBoundingClientRect = () => at(0, HEIGHT)
  Object.defineProperty(scroller, 'scrollTop', {
    get: () => top,
    set: (to: number) => {
      const next = Math.min(Math.max(0, to), Math.max(0, rows * ROW - HEIGHT))
      if (next === top) return
      top = next
      scroller.dispatchEvent(new Event('scroll'))
    },
  })
  scroller.addEventListener('scroll', () => {
    if (missing > 0) {
      missing -= 1
      return
    }
    heard = top
    draw()
    if (Math.floor(heard / ROW) <= 5) asked.push(heard)
  })
  draw()
  return {
    scroller,
    asked,
    /** The next `times` scrolls go unheard. */
    miss: (times: number) => {
      missing = times
    },
    /** An older page of `more` rows lands; what was on screen stays. */
    land: (more: number) => {
      rows += more
      top += more * ROW
      heard = top
      draw()
    },
    /**
     * The same, where a scroll was not heard of yet: the rows on the screen
     * are drawn at their new place, and the scroll stays where it was.
     */
    landLost: (more: number) => {
      rows += more
      heard += more * ROW
      draw()
    },
    /** A scroll whose event has not come yet, to anyone. */
    slip: (to: number) => {
      top = to
    },
  }
}

beforeEach(() => {
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'requestAnimationFrame',
      'cancelAnimationFrame',
    ],
  })
})
afterEach(() => {
  vi.useRealTimers()
})

test('a scroll the list missed as a page landed is told again, and the next page asked for', () => {
  const { scroller, asked, land, miss } = thread(30)
  const watch = watchThread(scroller)
  land(30)
  watch.landed()
  miss(1)
  scroller.scrollTop = 0
  expect(standsUndrawn(scroller)).toBe(true)
  expect(asked).toEqual([])
  vi.advanceTimersToNextFrame()
  expect(standsUndrawn(scroller)).toBe(false)
  expect(asked.length).toBeGreaterThan(0)
  watch.stop()
})

test('a scroll that nobody has heard of as a page lands is kept, with what it showed', () => {
  const { scroller, landLost, slip } = thread(30)
  const watch = watchThread(scroller)
  scroller.scrollTop = 130
  slip(0)
  landLost(30)
  expect(standsUndrawn(scroller)).toBe(true)
  watch.landed()
  expect(standsUndrawn(scroller)).toBe(false)
  expect(scroller.scrollTop).toBe(1_200)
  watch.stop()
})

test('what was on the screen is put back where the list lost it as a page landed', () => {
  const { scroller, landLost } = thread(30)
  const watch = watchThread(scroller)
  scroller.scrollTop = 130
  scroller.scrollTop = 100
  landLost(30)
  expect(standsUndrawn(scroller)).toBe(true)
  watch.landed()
  expect(standsUndrawn(scroller)).toBe(false)
  expect(scroller.scrollTop).toBe(1_300)
  vi.advanceTimersByTime(1_000)
  expect(scroller.scrollTop).toBe(1_300)
  watch.stop()
})

test('a scroll missed at any other time is told again once it rests', () => {
  const { scroller, land, miss } = thread(30)
  land(60)
  const watch = watchThread(scroller)
  miss(1)
  scroller.scrollTop = 300
  expect(standsUndrawn(scroller)).toBe(true)
  vi.advanceTimersByTime(150)
  expect(standsUndrawn(scroller)).toBe(true)
  vi.advanceTimersByTime(100)
  expect(standsUndrawn(scroller)).toBe(false)
  expect(scroller.scrollTop).toBe(299)
  watch.stop()
})

test('a thread its list knows the place of is not moved', () => {
  const { scroller, land } = thread(30)
  const watch = watchThread(scroller)
  land(30)
  watch.landed()
  vi.advanceTimersByTime(1_000)
  expect(scroller.scrollTop).toBe(1_200)
  scroller.scrollTop = 700
  vi.advanceTimersByTime(1_000)
  expect(scroller.scrollTop).toBe(700)
  expect(vi.getTimerCount()).toBe(0)
  watch.stop()
})

test('a list that never answers is let be', () => {
  const { scroller, land, miss } = thread(30)
  land(60)
  const watch = watchThread(scroller)
  miss(1_000)
  scroller.scrollTop = 300
  vi.advanceTimersByTime(10_000)
  expect(vi.getTimerCount()).toBe(0)
  watch.stop()
})
