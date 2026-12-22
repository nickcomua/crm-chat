import * as Effect from 'effect/Effect'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'

import { changesOf, keepMoving, letGo } from './mediaOpening'

/** What the player reports: position, length, and whether it plays. */
export type AudioState = {
  readonly time: number
  readonly duration: number
  readonly playing: boolean
  readonly ended: boolean
}

/**
 * The page's one audio player, for voice notes and audio files. It lives on
 * an element that stays on the page, so playback continues while the thread
 * scrolls or another chat opens, as in Telegram. The Model says what to
 * play (`src`), whether to play, and where to seek (`seekAt`, applied when
 * `seekNonce` changes); the player reports its position back.
 */
export const PlayAudio = Mount.makeStream(
  'PlayAudio',
  {
    args: {
      src: Schema.String,
      playing: Schema.Boolean,
      seekAt: Schema.Number,
      seekNonce: Schema.Number,
      // The player bar's speed (1, 1.5 or 2).
      rate: Schema.Number,
    },
  },
  (_node: HTMLElement, first, changes) =>
    Stream.callback<AudioState>(
      Effect.fnUntraced(function* (queue) {
        const audio = yield* Effect.acquireRelease(
          Effect.sync(() => new Audio()),
          player => Effect.sync(() => letGo(player)),
        )
        const changing = yield* Effect.acquireRelease(
          Effect.sync(() => changesOf(audio)),
          waiting => Effect.sync(() => waiting.drop()),
        )
        const report = () => {
          // Still the file before.
          if (changing.waits()) {
            return
          }
          Queue.offerUnsafe(queue, {
            time: audio.currentTime,
            duration: Number.isFinite(audio.duration) ? audio.duration : 0,
            playing: !audio.paused && !audio.ended,
            ended: audio.ended,
          })
        }
        for (const event of [
          'timeupdate',
          'play',
          'pause',
          'ended',
          'loadedmetadata',
        ]) {
          audio.addEventListener(event, report)
        }
        // It is not in the page, where `watchOpenings` would see it.
        audio.addEventListener('play', () => keepMoving(audio))
        let nonce = first.seekNonce
        const apply = (args: typeof first) => {
          if (args.src !== '' && audio.getAttribute('src') !== args.src) {
            audio.src = args.src
          }
          if (args.seekNonce !== nonce) {
            nonce = args.seekNonce
            audio.currentTime = args.seekAt
            report()
          }
          if (audio.playbackRate !== args.rate) {
            audio.playbackRate = args.rate
          }
          if (args.playing && args.src !== '' && audio.paused) {
            audio.play().catch(() => report())
          } else if (!args.playing && !audio.paused) {
            audio.pause()
          }
        }
        apply(first)
        yield* Stream.runForEach(changes, args =>
          Effect.sync(() => changing.make(() => apply(args))),
        ).pipe(Effect.forkScoped)
      }),
    ),
)
