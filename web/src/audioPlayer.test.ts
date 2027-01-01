import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { Mount, UiSchema } from 'effect/ui'
import { BrowserHost, Html } from 'effect/ui/html'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'

import { type AudioState, PlayAudio } from './audioPlayer'

/** An `Audio` as far as the player uses one; its events come later, as a
 *  browser's do. */
class FakeAudio extends EventTarget {
  static last: FakeAudio
  paused = true
  ended = false
  duration = Number.NaN
  currentTime = 0
  playbackRate = 1
  volume = 1
  attributes = new Map<string, string>()
  constructor() {
    super()
    FakeAudio.last = this
  }
  get src() {
    return this.attributes.get('src') ?? ''
  }
  set src(url: string) {
    this.attributes.set('src', url)
    this.paused = true
    this.currentTime = 0
  }
  getAttribute(name: string) {
    return this.attributes.get(name) ?? null
  }
  removeAttribute(name: string) {
    this.attributes.delete(name)
  }
  load() {}
  play() {
    this.paused = false
    this.says('play')
    return Promise.resolve()
  }
  pause() {
    this.paused = true
    this.says('pause')
  }
  says(event: string) {
    setTimeout(() => this.dispatchEvent(new Event(event)))
  }
}

beforeEach(() => {
  vi.stubGlobal('Audio', FakeAudio)
})
afterEach(() => {
  vi.unstubAllGlobals()
})

const Said = UiSchema.TaggedEnum({
  Reported: { time: Schema.Number, playing: Schema.Boolean },
})

// The page's part: whether it plays is what the player last said, and a seek
// (a new `seekNonce`) plays on.
const Page = Html.component({
  name: 'PlayerPage',
  props: Schema.Struct({
    src: Schema.String,
    seekAt: Schema.Number,
    seekNonce: Schema.Number,
  }),
  model: Schema.Struct({
    seen: Schema.Number,
    playing: Schema.Boolean,
    time: Schema.Number,
  }),
  message: Said,
}).make({
  init: $ =>
    $.set({
      seen: $.props.seekNonce,
      playing: true,
      time: $.props.seekAt,
    }),
  update: {
    Reported: ($, { time, playing }) =>
      $.evolve({ time, playing, seen: $.props.seekNonce }),
  },
  view: (h, model) =>
    h.div.onMount(
      PlayAudio({
        src: h.props.src,
        playing: model.playing || model.seen !== h.props.seekNonce,
        seekAt: h.props.seekAt,
        seekNonce: h.props.seekNonce,
        rate: 1,
      }).pipe(
        Mount.map(({ time, playing }: AudioState) =>
          Said.Reported({ time, playing }),
        ),
      ),
    ),
})

const settle = Effect.promise(
  () => new Promise<void>(resolve => setTimeout(resolve, 20)),
)

const played = (
  steps: ReadonlyArray<{ src: string; seekAt: number; seekNonce: number }>,
) =>
  Effect.gen(function* () {
    const container = document.createElement('div')
    const [first, ...rest] = steps
    const root = yield* BrowserHost.mountEffect(Page, first!, container, {
      head: false,
    })
    yield* settle
    for (const step of rest) {
      root.setProps(step)
      yield* settle
    }
    const audio = FakeAudio.last
    return {
      plays: !audio.paused,
      at: audio.currentTime,
      shown: root.model()?.playing,
    }
  }).pipe(Effect.scoped, Effect.runPromise)

test('a seek while the file still loads plays from there once it has come', async () => {
  expect(
    await played([
      { src: '', seekAt: 0, seekNonce: 0 },
      { src: '', seekAt: 1, seekNonce: 1 },
      { src: '', seekAt: 1.5, seekNonce: 2 },
      { src: 'blob:voice', seekAt: 1.5, seekNonce: 2 },
    ]),
  ).toEqual({ plays: true, at: 1.5, shown: true })
})

test('a track started in its middle plays from there', async () => {
  expect(
    await played([
      { src: '', seekAt: 1.5, seekNonce: 1 },
      { src: 'blob:voice', seekAt: 1.5, seekNonce: 1 },
    ]),
  ).toEqual({ plays: true, at: 1.5, shown: true })
})
