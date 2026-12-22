import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { Mount, UiSchema } from 'effect/ui'
import { BrowserHost, Html } from 'effect/ui/html'
import { describe, expect, it, vi } from 'vitest'

import { PlayRoundVideo, type RoundEvent, tapTracker } from './roundVideo'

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

/** Makes a video play as a browser's does: at once, its events later. */
const asInABrowser = (video: HTMLVideoElement) => {
  // `turns`: how often it was set playing or paused.
  const state = { paused: true, time: 0, turns: 0 }
  const turn = (paused: boolean) => {
    if (state.paused !== paused) {
      state.paused = paused
      state.turns += 1
      setTimeout(() =>
        video.dispatchEvent(new Event(paused ? 'pause' : 'play')),
      )
    }
  }
  Object.defineProperties(video, {
    paused: { get: () => state.paused },
    ended: { value: false },
    duration: { value: 6 },
    currentTime: {
      get: () => state.time,
      set: (time: number) => {
        state.time = time
      },
    },
    play: {
      value: async () => {
        turn(false)
      },
    },
    pause: { value: () => turn(true) },
  })
  return state
}

const Said = UiSchema.TaggedEnum({
  Reported: { playing: Schema.Boolean },
  Sought: {},
  Other: {},
})

// The page's part: whether it plays is what the circle last said, and a seek
// plays on.
const Circle = Html.component({
  name: 'CirclePage',
  props: Schema.Struct({ src: Schema.String }),
  model: Schema.Struct({ playing: Schema.Boolean, seekNonce: Schema.Number }),
  message: Said,
}).make({
  init: $ => $.set({ playing: false, seekNonce: 0 }),
  update: {
    Reported: ($, { playing }) => $.evolve({ playing }),
    Sought: $ => $.evolve({ playing: true, seekNonce: nonce => nonce + 1 }),
    Other: $ => $,
  },
  view: (h, model) =>
    h.div.children(
      h.button.on('click', Said.Sought()).children('Seek'),
      h.div
        .onMount(
          PlayRoundVideo({
            src: h.props.src,
            playing: model.playing,
            seekAt: 2,
            seekNonce: model.seekNonce,
            rate: 1,
            startAt: 0,
          }).pipe(
            Mount.map((event: RoundEvent) =>
              event.kind === 'state'
                ? Said.Reported({ playing: event.playing })
                : Said.Other(),
            ),
          ),
        )
        .children(
          h.props.src === '' ? null : h.video.attrs({ src: h.props.src }),
        ),
    ),
})

const settle = Effect.promise(
  () => new Promise<void>(resolve => setTimeout(resolve, 100)),
)

const sought = (file: 'there' | 'still to come') =>
  Effect.gen(function* () {
    const create = document.createElement.bind(document)
    let video: ReturnType<typeof asInABrowser> | undefined
    vi.spyOn(document, 'createElement').mockImplementation(
      (name: string, options?: ElementCreationOptions) => {
        const element = create(name, options)
        if (element instanceof HTMLVideoElement) {
          video = asInABrowser(element)
        }
        return element
      },
    )
    const container = create('div')
    document.body.append(container)
    const root = yield* BrowserHost.mountEffect(
      Circle,
      { src: file === 'there' ? 'blob:round' : '' },
      container,
      { head: false },
    )
    yield* settle
    container.querySelector('button')!.click()
    yield* settle
    root.setProps({ src: 'blob:round' })
    yield* settle
    vi.restoreAllMocks()
    const seen = {
      plays: video?.paused === false,
      at: video?.time,
      turns: video?.turns,
      shown: root.model()?.playing,
    }
    container.remove()
    return seen
  }).pipe(Effect.scoped, Effect.runPromise)

describe('a seek in a round video that does not play', () => {
  const plays = { plays: true, at: 2, turns: 1, shown: true }

  it('plays it from there, without a stop in between', async () => {
    expect(await sought('there')).toEqual(plays)
  })

  it('holds until its file has come', async () => {
    expect(await sought('still to come')).toEqual(plays)
  })
})
