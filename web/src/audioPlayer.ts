import * as Effect from 'effect/Effect'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'

import { apartFromPage, changesOf, keepMoving, letGo } from './mediaOpening'

/** What the player reports: position, length, and whether it plays. */
export type AudioState = {
  readonly time: number
  readonly duration: number
  readonly playing: boolean
  readonly ended: boolean
  /** The file does not play. */
  readonly failed: boolean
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
        // Where a file that never came back from a seek was to go on.
        let lost: { src: string; at: number } | undefined
        const made = () => {
          const player = apartFromPage(new Audio())
          for (const event of [
            'timeupdate',
            'play',
            'pause',
            'ended',
            'loadedmetadata',
          ]) {
            player.addEventListener(event, () => {
              if (player === audio) {
                report()
              }
            })
          }
          player.addEventListener('error', () => {
            if (player === audio && !changing.waits()) {
              Queue.offerUnsafe(queue, {
                time: 0,
                duration: 0,
                playing: false,
                ended: false,
                failed: true,
              })
            }
          })
          // It is not in the page, where `watchOpenings` would see it.
          player.addEventListener('play', () => keepMoving(player))
          return player
        }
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
            failed: false,
          })
        }
        let audio = made()
        yield* Effect.addFinalizer(() => Effect.sync(() => letGo(audio)))
        const changing = yield* Effect.acquireRelease(
          Effect.sync(() =>
            changesOf(audio, () => {
              lost = { src: audio.src, at: audio.currentTime }
              audio = made()
              return audio
            }),
          ),
          waiting => Effect.sync(() => waiting.drop()),
        )
        let nonce = 0
        const apply = (args: typeof first) => {
          // The file is still to come: nothing to seek in or to play, and
          // saying so would read as a pause.
          if (args.src === '' && audio.getAttribute('src') === null) {
            return
          }
          if (args.src !== '' && audio.getAttribute('src') !== args.src) {
            audio.src = args.src
            if (lost !== undefined && lost.src === audio.src && lost.at > 0) {
              audio.currentTime = lost.at
            }
            lost = undefined
          }
          const sought = args.seekNonce !== nonce
          if (sought) {
            nonce = args.seekNonce
            audio.currentTime = args.seekAt
          }
          if (audio.playbackRate !== args.rate) {
            audio.playbackRate = args.rate
          }
          if (args.playing && args.src !== '' && audio.paused) {
            audio.play().catch(() => report())
          } else if (!args.playing && !audio.paused) {
            audio.pause()
          }
          // Only now is it known whether it plays on from there.
          if (sought) {
            report()
          }
        }
        apply(first)
        yield* Stream.runForEach(changes, args =>
          Effect.sync(() => changing.make(() => apply(args))),
        ).pipe(Effect.forkScoped)
      }),
    ),
)
