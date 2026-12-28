import { describe, expect, it } from 'vitest'

import { CANCEL_PX, LOCK_PX, recordGestures, recordHint } from './recordButton'

describe('the record button', () => {
  it('switches between voice and video on a click', () => {
    const button = recordGestures()
    expect(button.down(100, 500)).toBeUndefined()
    expect(button.up(102, false)).toEqual({ kind: 'tap' })
  })

  it('is clicked by a press that ends before it records', () => {
    // However long: a busy page runs the hold's timer late. On a locked
    // recording the button is Send.
    const button = recordGestures()
    button.down(100, 500)
    expect(button.up(102, false)).toEqual({ kind: 'tap' })
    expect(button.held()).toBeUndefined()
  })

  it('records once held, and sends when let go', () => {
    const button = recordGestures()
    button.down(100, 500)
    expect(button.held()).toEqual({ kind: 'start' })
    // Only once.
    expect(button.held()).toBeUndefined()
    expect(button.move(95, 490)).toBeUndefined()
    expect(button.up(95, false)).toEqual({
      kind: 'release',
      cancel: false,
    })
  })

  it('cancels when let go far to the left, and says so on the way', () => {
    const button = recordGestures()
    button.down(300, 500)
    button.held()
    expect(button.move(300 - CANCEL_PX, 505)).toEqual({
      kind: 'drag',
      cancelling: true,
    })
    // Back again: letting go would send.
    expect(button.move(290, 505)).toEqual({ kind: 'drag', cancelling: false })
    button.move(300 - CANCEL_PX - 10, 505)
    expect(button.up(300 - CANCEL_PX - 10, false)).toEqual({
      kind: 'release',
      cancel: true,
    })
  })

  it('locks when dragged up, and then letting go does nothing', () => {
    const button = recordGestures()
    button.down(100, 500)
    button.held()
    expect(button.move(100, 500 - LOCK_PX)).toEqual({ kind: 'lock' })
    expect(button.up(100, false)).toBeUndefined()
  })

  it('cancels a held recording the system takes the pointer from', () => {
    const button = recordGestures()
    button.down(100, 500)
    button.held()
    expect(button.up(100, true)).toEqual({
      kind: 'release',
      cancel: true,
    })
    // A press the system took before it was held is nothing.
    button.down(100, 500)
    expect(button.up(100, true)).toBeUndefined()
  })

  it('says what a click and a hold do, as Telegram Desktop', () => {
    expect(recordHint('Voice')).toBe(
      'Hold to record audio. Click to switch to video.',
    )
    expect(recordHint('Video')).toBe(
      'Hold to record video. Click to switch to audio.',
    )
  })
})
