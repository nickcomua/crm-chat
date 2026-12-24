import * as Effect from 'effect/Effect'
import * as Queue from 'effect/Queue'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'

import { t } from './words'

/*
 * The composer's record button, as Telegram's: a click switches between a
 * voice and a video message; holding it records one, which goes when it is
 * let go. Dragged up while held, the recording locks and goes on hands-free
 * (the button, now Send, and Cancel finish it); let go far to the left, it
 * is cancelled.
 */

/** What the record button tells the page. */
export type RecordGesture =
  // A click (a short press): switch between voice and video, or send a
  // recording that goes on hands-free.
  | { readonly kind: 'tap' }
  // Held long enough: start recording, held.
  | { readonly kind: 'start' }
  // Dragged up while held: go on hands-free.
  | { readonly kind: 'lock' }
  // Let go while held: send, or cancel when let go far to the left.
  | { readonly kind: 'release'; readonly cancel: boolean }
  // While held, whether letting go now would cancel (for the hint).
  | { readonly kind: 'drag'; readonly cancelling: boolean }
  // Enter or Space: start a hands-free recording, or send one.
  | { readonly kind: 'key' }

// A press longer than this records; a shorter one is a click.
export const HOLD_MS = 250
// A finger's click comes at most this long after it lifts.
const TOUCH_CLICK_MS = 500
// Dragged up this far while held, the recording locks.
export const LOCK_PX = 80
// Let go this far left of where it was pressed, the recording is cancelled.
export const CANCEL_PX = 120

/**
 * Turns the button's pointer events into gestures. Pure, so it can be
 * tested without a page: `down`, `move` and `up` take where and when, and
 * return what to tell the page (if anything); `held` is what the timer
 * calls once `HOLD_MS` passed with the button still down.
 */
export const recordGestures = () => {
  let press: { x: number; y: number; at: number } | undefined
  let held = false
  let cancelling = false
  return {
    down: (x: number, y: number, at: number): RecordGesture | undefined => {
      press = { x, y, at }
      held = false
      cancelling = false
      return undefined
    },
    /** The hold timer fired: still pressed, so it records. */
    held: (): RecordGesture | undefined => {
      if (press === undefined || held) {
        return undefined
      }
      held = true
      return { kind: 'start' }
    },
    move: (x: number, y: number): RecordGesture | undefined => {
      if (press === undefined || !held) {
        return undefined
      }
      if (press.y - y >= LOCK_PX) {
        press = undefined
        held = false
        return { kind: 'lock' }
      }
      const now = press.x - x >= CANCEL_PX
      if (now !== cancelling) {
        cancelling = now
        return { kind: 'drag', cancelling }
      }
      return undefined
    },
    up: (
      x: number,
      at: number,
      aborted: boolean,
    ): RecordGesture | undefined => {
      const pressed = press
      const wasHeld = held
      press = undefined
      held = false
      cancelling = false
      if (pressed === undefined) {
        return undefined
      }
      if (wasHeld) {
        return {
          kind: 'release',
          cancel: aborted || pressed.x - x >= CANCEL_PX,
        }
      }
      return !aborted && at - pressed.at < HOLD_MS ? { kind: 'tap' } : undefined
    },
  }
}

/**
 * The gestures on the record button (`recordGestures`). It stays on the
 * button while a recording is held, so it hears the button let go.
 */
export const RecordButton = Mount.makeStream(
  'RecordButton',
  { args: {} },
  (node: HTMLElement) =>
    Stream.callback<RecordGesture>(
      Effect.fnUntraced(function* (queue) {
        const gestures = recordGestures()
        let timer: ReturnType<typeof setTimeout> | undefined
        const tell = (gesture: RecordGesture | undefined) => {
          if (gesture !== undefined) {
            Queue.offerUnsafe(queue, gesture)
          }
        }
        const stopTimer = () => {
          if (timer !== undefined) {
            clearTimeout(timer)
            timer = undefined
          }
        }
        // When this button was set up: a click from before is not its own.
        const mountedAt = performance.now()
        // The pointer that pressed it; a second finger is ignored.
        let pointer: number | undefined
        // A press came since the last click: that click is the pointer's.
        let pressed = false
        let forget: ReturnType<typeof setTimeout> | undefined
        const down = (event: PointerEvent) => {
          if (event.button !== 0 || !event.isPrimary || pointer !== undefined) {
            return
          }
          pointer = event.pointerId
          pressed = true
          clearTimeout(forget)
          // The button keeps the pointer, so its release is heard even
          // when it is let go elsewhere.
          try {
            node.setPointerCapture(event.pointerId)
          } catch {
            // Released already: its pointerup follows.
          }
          // No text selection or focus change while held.
          event.preventDefault()
          tell(gestures.down(event.clientX, event.clientY, event.timeStamp))
          stopTimer()
          timer = setTimeout(() => {
            timer = undefined
            tell(gestures.held())
          }, HOLD_MS)
        }
        const move = (event: PointerEvent) => {
          if (event.pointerId === pointer) {
            tell(gestures.move(event.clientX, event.clientY))
          }
        }
        const up = (event: PointerEvent) => {
          if (event.pointerId !== pointer) {
            return
          }
          pointer = undefined
          stopTimer()
          // The click that follows a release comes in the same task, or a
          // little later from a finger; once it has, the next click may be
          // the keyboard's again.
          clearTimeout(forget)
          forget = setTimeout(
            () => {
              pressed = false
            },
            event.pointerType === 'touch' ? TOUCH_CLICK_MS : 0,
          )
          tell(
            gestures.up(
              event.clientX,
              event.timeStamp,
              event.type !== 'pointerup',
            ),
          )
        }
        // A click with no press before it, and no pointer behind it
        // (`detail` 0), is the keyboard's (Enter or Space). A pointer's click
        // is the gestures' to judge: the one that ends a hold or a lock must
        // not send. And the click that sends a typed message (the Send
        // button this element was) reaches this mount when it is attached
        // in the middle of that click: `detail` is 1, so it is no key.
        // A pointer's click with no press seen before it (while the page
        // holds another button as pressed, a press brings no pointerdown):
        // a tap. Not the click this button appeared in, which came first.
        const click = (event: MouseEvent) => {
          if (!pressed) {
            if (event.detail === 0) {
              tell({ kind: 'key' })
            } else if (event.timeStamp > mountedAt) {
              tell({ kind: 'tap' })
            }
          }
          pressed = false
        }
        // A long press must not open the page's or the system's menu.
        const menu = (event: Event) => event.preventDefault()
        yield* Effect.acquireRelease(
          Effect.sync(() => {
            node.addEventListener('pointerdown', down)
            node.addEventListener('pointermove', move)
            node.addEventListener('pointerup', up)
            node.addEventListener('pointercancel', up)
            // The capture lost (the page took the pointer): as a cancel.
            node.addEventListener('lostpointercapture', up)
            node.addEventListener('click', click)
            node.addEventListener('contextmenu', menu)
          }),
          () =>
            Effect.sync(() => {
              stopTimer()
              clearTimeout(forget)
              node.removeEventListener('pointerdown', down)
              node.removeEventListener('pointermove', move)
              node.removeEventListener('pointerup', up)
              node.removeEventListener('pointercancel', up)
              node.removeEventListener('lostpointercapture', up)
              node.removeEventListener('click', click)
              node.removeEventListener('contextmenu', menu)
            }),
        )
      }),
    ),
)

/** Telegram Desktop's hint on the button. */
export const recordHint = (mode: 'Voice' | 'Video'): string =>
  mode === 'Voice'
    ? t('Hold to record audio. Click to switch to video.')
    : t('Hold to record video. Click to switch to audio.')
