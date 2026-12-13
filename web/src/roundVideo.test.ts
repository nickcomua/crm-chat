import { describe, expect, it } from 'vitest'

import { tapTracker } from './roundVideo'

describe("a round video's tap", () => {
  it('is a press and release in place, counted by its click', () => {
    const taps = tapTracker()
    taps.down(100, 100, 0, false)
    taps.move(104, 103)
    taps.up(120, false)
    expect(taps.click()).toBe(true)
  })

  it('is a click with no press seen first', () => {
    // While the page holds another button as pressed, a press brings no
    // pointerdown, only a click.
    expect(tapTracker().click()).toBe(true)
  })

  it('is not a drag, a long press, a cancelled press or a seek on the ring', () => {
    const dragged = tapTracker()
    dragged.down(100, 100, 0, false)
    dragged.move(130, 100)
    dragged.up(100, false)
    expect(dragged.click()).toBe(false)

    const held = tapTracker()
    held.down(100, 100, 0, false)
    held.up(600, false)
    expect(held.click()).toBe(false)

    const cancelled = tapTracker()
    cancelled.down(100, 100, 0, false)
    cancelled.up(50, true)
    expect(cancelled.click()).toBe(false)

    const seek = tapTracker()
    seek.down(10, 100, 0, true)
    seek.up(80, false)
    expect(seek.click()).toBe(false)
  })

  it('starts over with each press', () => {
    const taps = tapTracker()
    taps.down(100, 100, 0, false)
    taps.move(160, 100)
    taps.up(100, false)
    expect(taps.click()).toBe(false)
    taps.down(100, 100, 1_000, false)
    taps.up(1_100, false)
    expect(taps.click()).toBe(true)
    // A click spent: the next one, unseen pressed, is a tap again.
    expect(taps.click()).toBe(true)
  })
})
