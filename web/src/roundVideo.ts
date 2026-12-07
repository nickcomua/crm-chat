import * as Effect from 'effect/Effect'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'

/** What a round video message reports to the page. */
export type RoundEvent =
  | { readonly kind: 'toggle' }
  | { readonly kind: 'seek'; readonly fraction: number }
  | {
      readonly kind: 'state'
      readonly time: number
      readonly duration: number
      readonly playing: boolean
      readonly ended: boolean
    }

// The outer part of the circle, as a fraction of its radius, is the ring a
// tap or drag seeks on; inside it a tap plays or pauses.
const RING = 0.72

/**
 * Plays a round video message in its circle, as Telegram does. A tap in the
 * middle plays or pauses; a tap or drag on the ring seeks, the ring being a
 * clock face from the top. The Model decides (`playing`, and `seekAt` when
 * `seekNonce` changes); this element's `<video>` does the playing and
 * reports where it is.
 */
export const PlayRoundVideo = Mount.makeStream(
  'PlayRoundVideo',
  {
    args: {
      src: Schema.String,
      playing: Schema.Boolean,
      seekAt: Schema.Number,
      seekNonce: Schema.Number,
    },
  },
  (node: HTMLElement, first, changes) =>
    Stream.callback<RoundEvent>(
      Effect.fnUntraced(function* (queue) {
        let args = first
        let nonce = first.seekNonce
        let seeking = false
        let wired: HTMLVideoElement | undefined
        const video = () => node.querySelector('video') ?? undefined
        const report = () => {
          const element = video()
          if (element === undefined) {
            return
          }
          Queue.offerUnsafe(queue, {
            kind: 'state',
            time: element.currentTime,
            duration: Number.isFinite(element.duration) ? element.duration : 0,
            playing: !element.paused && !element.ended,
            ended: element.ended,
          })
        }
        // The `<video>` appears once its file has loaded; follow whichever
        // element is there now.
        const wire = () => {
          const element = video()
          if (element === undefined || element === wired) {
            return element
          }
          wired = element
          for (const event of [
            'timeupdate',
            'play',
            'pause',
            'ended',
            'loadedmetadata',
          ]) {
            element.addEventListener(event, report)
          }
          return element
        }
        const apply = () => {
          const element = wire()
          if (element === undefined || args.src === '') {
            return
          }
          if (args.seekNonce !== nonce) {
            nonce = args.seekNonce
            element.currentTime = args.seekAt
            report()
          }
          if (args.playing && element.paused) {
            element.play().catch(() => report())
          } else if (!args.playing && !element.paused) {
            element.pause()
          }
        }
        const fractionAt = (event: PointerEvent) => {
          const box = node.getBoundingClientRect()
          const x = event.clientX - (box.left + box.width / 2)
          const y = event.clientY - (box.top + box.height / 2)
          const onRing = Math.hypot(x, y) >= (box.width / 2) * RING
          // Clockwise from twelve o'clock, 0 to 1.
          const angle = Math.atan2(x, -y)
          return {
            onRing,
            fraction: (angle < 0 ? angle + 2 * Math.PI : angle) / (2 * Math.PI),
          }
        }
        const down = (event: PointerEvent) => {
          const { onRing, fraction } = fractionAt(event)
          if (onRing && args.src !== '' && (video()?.duration ?? 0) > 0) {
            seeking = true
            node.setPointerCapture(event.pointerId)
            Queue.offerUnsafe(queue, { kind: 'seek', fraction })
          } else {
            Queue.offerUnsafe(queue, { kind: 'toggle' })
          }
          event.preventDefault()
        }
        const move = (event: PointerEvent) => {
          if (seeking) {
            Queue.offerUnsafe(queue, {
              kind: 'seek',
              fraction: fractionAt(event).fraction,
            })
          }
        }
        const up = () => {
          seeking = false
        }
        yield* Effect.acquireRelease(
          Effect.sync(() => {
            node.addEventListener('pointerdown', down)
            node.addEventListener('pointermove', move)
            node.addEventListener('pointerup', up)
            node.addEventListener('pointercancel', up)
          }),
          () =>
            Effect.sync(() => {
              node.removeEventListener('pointerdown', down)
              node.removeEventListener('pointermove', move)
              node.removeEventListener('pointerup', up)
              node.removeEventListener('pointercancel', up)
              wired?.removeEventListener('timeupdate', report)
              video()?.pause()
            }),
        )
        apply()
        yield* Stream.runForEach(changes, next =>
          Effect.sync(() => {
            args = next
            apply()
            // A `<video>` rendered in the same change is in the page a
            // frame later.
            requestAnimationFrame(apply)
          }),
        ).pipe(Effect.forkScoped)
      }),
    ),
)
