import * as Effect from 'effect/Effect'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'

import { ASIDE, STANDS_IN } from './mediaOpening'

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
// A tap is shorter than a long press (the message's menu) and moves less
// than a drag.
const TAP_MS = 450
const TAP_SLOP_PX = 10

/**
 * Whether a press on the circle's middle is a tap, which plays or pauses.
 * The tap counts with the `click` that ends it, not with the pointer
 * events: while the page holds another button as pressed (after a context
 * menu took the release, say) a press brings no `pointerdown`, only a
 * `click`. What the pointer did meanwhile can spoil it: a drag, a long
 * press (the message's menu), a press on the ring (a seek), a cancel.
 */
export const tapTracker = () => {
  let press: { x: number; y: number; at: number } | undefined
  let spoiled = false
  return {
    down: (x: number, y: number, at: number, onRing: boolean) => {
      press = onRing ? undefined : { x, y, at }
      spoiled = onRing
    },
    move: (x: number, y: number) => {
      if (
        press !== undefined &&
        Math.hypot(x - press.x, y - press.y) > TAP_SLOP_PX
      ) {
        press = undefined
        spoiled = true
      }
    },
    up: (at: number, cancelled: boolean) => {
      if (press !== undefined && (cancelled || at - press.at >= TAP_MS)) {
        spoiled = true
      }
      press = undefined
    },
    /** A click: true when it ends a tap. */
    click: (): boolean => {
      const tap = !spoiled
      spoiled = false
      return tap
    },
  }
}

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
      // The player bar's speed (1, 1.5 or 2).
      rate: Schema.Number,
      // Where the player is: a new `<video>` (the circle back in view, or
      // the same message full screen) goes on from there, not from 0.
      startAt: Schema.Number,
    },
  },
  (node: HTMLElement, first, changes) =>
    Stream.callback<RoundEvent>(
      Effect.fnUntraced(function* (queue) {
        let args = first
        let nonce = first.seekNonce
        let seeking = false
        let wired: HTMLVideoElement | undefined
        const video = () =>
          node.querySelector<HTMLVideoElement>(`video:not([${ASIDE}])`) ??
          undefined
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
          if (args.startAt > 0) {
            element.currentTime = args.startAt
          }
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
          const sought = args.seekNonce !== nonce
          if (sought) {
            nonce = args.seekNonce
            element.currentTime = args.seekAt
          }
          if (element.playbackRate !== args.rate) {
            element.playbackRate = args.rate
          }
          if (args.playing && element.paused) {
            element.play().catch(() => report())
          } else if (!args.playing && !element.paused) {
            element.pause()
          }
          // Only now is it known whether it plays on from there; said before,
          // it read as a pause.
          if (sought) {
            report()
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
        // A tap in the middle plays or pauses (`tapTracker`); a press on
        // the ring seeks, and a drag along it goes on seeking.
        const taps = tapTracker()
        const down = (event: PointerEvent) => {
          if (event.button !== 0) {
            return
          }
          const { onRing, fraction } = fractionAt(event)
          const seeks =
            onRing && args.src !== '' && (video()?.duration ?? 0) > 0
          taps.down(event.clientX, event.clientY, event.timeStamp, seeks)
          if (seeks) {
            seeking = true
            node.setPointerCapture(event.pointerId)
            Queue.offerUnsafe(queue, { kind: 'seek', fraction })
          }
          event.preventDefault()
        }
        const move = (event: PointerEvent) => {
          if (seeking) {
            Queue.offerUnsafe(queue, {
              kind: 'seek',
              fraction: fractionAt(event).fraction,
            })
          } else {
            taps.move(event.clientX, event.clientY)
          }
        }
        const up = (event: PointerEvent) => {
          seeking = false
          taps.up(event.timeStamp, event.type !== 'pointerup')
        }
        const click = (event: MouseEvent) => {
          if (event.button === 0 && taps.click()) {
            Queue.offerUnsafe(queue, { kind: 'toggle' })
          }
        }
        yield* Effect.acquireRelease(
          Effect.sync(() => {
            node.addEventListener('pointerdown', down)
            node.addEventListener('pointermove', move)
            node.addEventListener('pointerup', up)
            node.addEventListener('pointercancel', up)
            node.addEventListener('click', click)
            node.addEventListener(STANDS_IN, apply)
          }),
          () =>
            Effect.sync(() => {
              node.removeEventListener('pointerdown', down)
              node.removeEventListener('pointermove', move)
              node.removeEventListener('pointerup', up)
              node.removeEventListener('pointercancel', up)
              node.removeEventListener('click', click)
              node.removeEventListener(STANDS_IN, apply)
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
