import * as Effect from 'effect/Effect'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'

import { type ReactionEvent, listenForReactions } from './reactionGestures'

/** A finished swipe in the open chat, or a double tap or a reaction pressed. */
export type SwipeEvent =
  | ReactionEvent
  | { readonly kind: 'back' }
  | { readonly kind: 'reply'; readonly messageId: string }

// A swipe decides its direction after this many pixels, and counts once
// it went this far (back: a share of the width) or this fast.
const DECIDE_PX = 12
const BACK_SHARE = 0.28
const REPLY_PX = 56
const FLICK_PX_PER_MS = 0.6
// A message follows the finger at most this far.
const REPLY_MAX_PX = 80

/** Elements a swipe never starts on: typing, sliders, the composer. */
const IGNORED = 'input, textarea, select, [data-no-swipe]'

/**
 * Telegram's phone gestures on the open chat, on this element: swipe right
 * to go back to the chat list, swipe a message left to reply to it. Touch
 * only; the element follows the finger and springs back if the swipe was
 * too short. Messages carry `data-message-id` (sent ones only).
 */
export const SwipeGestures = Mount.makeStream(
  'SwipeGestures',
  { args: { back: Schema.Boolean, reply: Schema.Boolean } },
  (node: HTMLElement, first, changes) =>
    Stream.callback<SwipeEvent>(
      Effect.fnUntraced(function* (queue) {
        let args = first
        yield* Stream.runForEach(changes, next =>
          Effect.sync(() => {
            args = next
          }),
        ).pipe(Effect.forkScoped)
        let start:
          | { readonly x: number; readonly y: number; readonly at: number }
          | undefined
        let mode: 'undecided' | 'back' | 'reply' | 'none' = 'none'
        let moved: HTMLElement | undefined
        let messageId = ''
        let dx = 0
        const settle = (element: HTMLElement | undefined) => {
          if (element === undefined) {
            return
          }
          element.style.transition = 'transform 0.18s ease-out, opacity 0.18s'
          element.style.transform = ''
          element.style.opacity = ''
          window.setTimeout(() => {
            element.style.transition = ''
          }, 200)
        }
        const onStart = (event: TouchEvent) => {
          const touch = event.touches[0]
          const target = event.target
          if (
            event.touches.length !== 1 ||
            touch === undefined ||
            (target instanceof Element && target.closest(IGNORED) !== null)
          ) {
            mode = 'none'
            return
          }
          start = { x: touch.clientX, y: touch.clientY, at: event.timeStamp }
          mode = 'undecided'
          dx = 0
          const row =
            target instanceof Element
              ? target.closest<HTMLElement>('[data-message-id]')
              : null
          moved = row ?? undefined
          messageId = row?.dataset['messageId'] ?? ''
        }
        const onMove = (event: TouchEvent) => {
          const touch = event.touches[0]
          if (start === undefined || touch === undefined || mode === 'none') {
            return
          }
          dx = touch.clientX - start.x
          const dy = touch.clientY - start.y
          if (mode === 'undecided') {
            if (Math.abs(dx) < DECIDE_PX && Math.abs(dy) < DECIDE_PX) {
              return
            }
            if (Math.abs(dx) < Math.abs(dy) * 1.4) {
              mode = 'none'
              return
            }
            if (dx > 0 && args.back) {
              mode = 'back'
              moved = node
            } else if (dx < 0 && args.reply && messageId !== '') {
              mode = 'reply'
            } else {
              mode = 'none'
              return
            }
          }
          // A horizontal swipe: the page does not scroll with it.
          event.preventDefault()
          if (mode === 'back') {
            node.style.transform = `translateX(${Math.max(0, dx)}px)`
            node.style.opacity = String(
              1 - Math.min(0.4, Math.max(0, dx) / node.clientWidth),
            )
          } else if (mode === 'reply' && moved !== undefined) {
            moved.style.transform = `translateX(${Math.max(-REPLY_MAX_PX, Math.min(0, dx))}px)`
          }
        }
        const onEnd = (event: TouchEvent) => {
          if (start === undefined) {
            return
          }
          const speed = Math.abs(dx) / Math.max(1, event.timeStamp - start.at)
          if (mode === 'back') {
            const done =
              dx > node.clientWidth * BACK_SHARE ||
              (dx > DECIDE_PX * 3 && speed > FLICK_PX_PER_MS)
            settle(node)
            if (done) {
              Queue.offerUnsafe(queue, { kind: 'back' })
            }
          } else if (mode === 'reply') {
            settle(moved)
            if (-dx > REPLY_PX) {
              Queue.offerUnsafe(queue, { kind: 'reply', messageId })
            }
          }
          start = undefined
          mode = 'none'
        }
        const onCancel = () => {
          if (mode === 'back') {
            settle(node)
          } else if (mode === 'reply') {
            settle(moved)
          }
          start = undefined
          mode = 'none'
        }
        yield* Effect.acquireRelease(
          Effect.sync(() =>
            listenForReactions(node, event => {
              Queue.offerUnsafe(queue, event)
            }),
          ),
          stop => Effect.sync(stop),
        )
        yield* Effect.acquireRelease(
          Effect.sync(() => {
            node.addEventListener('touchstart', onStart, { passive: true })
            node.addEventListener('touchmove', onMove, { passive: false })
            node.addEventListener('touchend', onEnd)
            node.addEventListener('touchcancel', onCancel)
          }),
          () =>
            Effect.sync(() => {
              node.removeEventListener('touchstart', onStart)
              node.removeEventListener('touchmove', onMove)
              node.removeEventListener('touchend', onEnd)
              node.removeEventListener('touchcancel', onCancel)
            }),
        )
      }),
    ),
)
