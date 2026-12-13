import * as Effect from 'effect/Effect'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Mount } from 'effect/ui'

/**
 * How far the photo is zoomed: scaled by `scale` about its top left corner,
 * then moved `x`, `y` pixels. Unzoomed is scale 1 at 0, 0.
 */
export type Zoom = {
  readonly scale: number
  readonly x: number
  readonly y: number
}

/** A point, in pixels. */
export type Point = { readonly x: number; readonly y: number }

/** A box, in pixels. */
export type Box = {
  readonly left: number
  readonly top: number
  readonly width: number
  readonly height: number
}

/** The fingers on the photo: the point between them and how far apart. */
export type Span = { readonly centre: Point; readonly distance: number }

/** A tap: when, and where on the screen. */
export type Tap = {
  readonly at: number
  readonly x: number
  readonly y: number
}

/** What the photo reports: it went past 1× or came back to it. */
export type ZoomEvent = { readonly zoomed: boolean }

export const UNZOOMED: Zoom = { scale: 1, x: 0, y: 0 }

// As in Telegram: up to 4×, a double tap goes to 2.5×, and a pinch let go
// below 1.05× springs back to 1×.
const MAX_SCALE = 4
const DOUBLE_TAP_SCALE = 2.5
const SNAP_BACK = 1.05
// A press is a tap if it moved at most this far and was this quick; two
// taps this close in time and place are a double tap.
const TAP_PX = 10
const TAP_MS = 300
const DOUBLE_TAP_MS = 300
const DOUBLE_TAP_PX = 30
// Ctrl+wheel: 100 pixels of wheel zoom by a factor of e. A trackpad pinch
// comes as many small deltas; a mouse notch (about 100) counts as 30, so it
// zooms by about a third.
const WHEEL_PX = 100
const WHEEL_STEP_PX = 30
const EASE = 'transform 0.2s ease-out'

// The inline styles this changes on the photo's element, put back when it
// goes.
const STYLES = [
  'transform',
  'transformOrigin',
  'transition',
  'touchAction',
  'cursor',
] as const

/** A scale the photo may have: 1× to 4×. */
export const clampScale = (scale: number): number =>
  Math.min(MAX_SCALE, Math.max(1, scale))

/**
 * Zooms to `scale` (kept to 1× to 4×) so that what is at `point` stays
 * there. `point` is in the element's own pixels, from its unzoomed top left.
 */
export const zoomAround = (zoom: Zoom, scale: number, point: Point): Zoom => {
  const next = clampScale(scale)
  const ratio = next / zoom.scale
  return {
    scale: next,
    x: point.x - (point.x - zoom.x) * ratio,
    y: point.y - (point.y - zoom.y) * ratio,
  }
}

/** Where `a` and `b` are together; one point alone has no spread. */
export const spanOf = (a: Point, b: Point | undefined): Span =>
  b === undefined
    ? { centre: a, distance: 0 }
    : {
        centre: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 },
        distance: Math.hypot(a.x - b.x, a.y - b.y),
      }

/**
 * The zoom while fingers move from `from` to `to`, starting at `start`:
 * spreading them zooms around the point between them, and that point
 * follows them. One finger (no spread) only moves the photo.
 */
export const pinchZoom = (start: Zoom, from: Span, to: Span): Zoom => {
  const zoomed =
    from.distance > 0 && to.distance > 0
      ? zoomAround(
          start,
          (start.scale * to.distance) / from.distance,
          from.centre,
        )
      : start
  return {
    scale: zoomed.scale,
    x: zoomed.x + to.centre.x - from.centre.x,
    y: zoomed.y + to.centre.y - from.centre.y,
  }
}

/**
 * Where the zoomed photo may sit along one side. Narrower than the frame,
 * it stays centred on its own place; wider, its edges may not come inside
 * the frame's.
 */
const clampAxis = (
  offset: number,
  scale: number,
  size: number,
  start: number,
  length: number,
): number => {
  const scaled = size * scale
  return scaled <= length
    ? (size - scaled) / 2
    : Math.min(start, Math.max(start + length - scaled, offset))
}

/**
 * Keeps the zoomed photo in `frame`: it can't be dragged past its edges, and
 * a side that fits stays centred. `size` is the photo's unzoomed size, and
 * `frame` is in the photo's own pixels, from its unzoomed top left.
 */
export const clampZoom = (
  zoom: Zoom,
  size: { readonly width: number; readonly height: number },
  frame: Box,
): Zoom =>
  zoom.scale <= 1
    ? UNZOOMED
    : {
        scale: zoom.scale,
        x: clampAxis(zoom.x, zoom.scale, size.width, frame.left, frame.width),
        y: clampAxis(zoom.y, zoom.scale, size.height, frame.top, frame.height),
      }

/** The zoom once the fingers are off: barely zoomed springs back to 1×. */
export const settleZoom = (
  zoom: Zoom,
  size: { readonly width: number; readonly height: number },
  frame: Box,
): Zoom => (zoom.scale < SNAP_BACK ? UNZOOMED : clampZoom(zoom, size, frame))

/** A double tap at `point`: back to 1× when zoomed, else 2.5× there. */
export const toggleZoom = (zoom: Zoom, point: Point): Zoom =>
  zoom.scale > 1 ? UNZOOMED : zoomAround(UNZOOMED, DOUBLE_TAP_SCALE, point)

/**
 * Whether `next` makes a double tap with `previous`: `previous` as it
 * ended, `next` as it started, close in time and place.
 */
export const isDoubleTap = (previous: Tap | undefined, next: Tap): boolean =>
  previous !== undefined &&
  next.at - previous.at <= DOUBLE_TAP_MS &&
  Math.hypot(next.x - previous.x, next.y - previous.y) <= DOUBLE_TAP_PX

/**
 * How much a ctrl+wheel zooms: up (negative) zooms in. Wheels that count in
 * lines (Firefox) or pages are turned into pixels first.
 */
export const wheelFactor = (deltaY: number, deltaMode: number): number => {
  const pixels =
    deltaMode === 1 ? deltaY * 16 : deltaMode === 2 ? deltaY * 400 : deltaY
  return Math.exp(
    -Math.max(-WHEEL_STEP_PX, Math.min(WHEEL_STEP_PX, pixels)) / WHEEL_PX,
  )
}

/** The CSS transform for a zoom (with `transform-origin: 0 0`). */
export const transformOf = (zoom: Zoom): string =>
  zoom.scale === 1 && zoom.x === 0 && zoom.y === 0
    ? ''
    : `translate(${zoom.x}px, ${zoom.y}px) scale(${zoom.scale})`

/** Sends a pointer's events to `node` until it goes up. */
const capture = (node: HTMLElement, pointerId: number) => {
  try {
    node.setPointerCapture(pointerId)
  } catch {
    // The pointer has already gone up.
  }
}

/**
 * Telegram's photo zoom in the media viewer, on the element that holds the
 * photo (its `<img>` inside). The element itself is scaled and moved, so
 * the zoomed photo can fill the whole viewer:
 *
 * - two fingers pinch from 1× to 4× around the point between them; let go
 *   below 1.05× the photo springs back. A pinch may start with a finger off
 *   the photo, anywhere in the element's parent (the viewer);
 * - zoomed, one finger or the mouse drags the photo, never past its edges;
 * - a double tap or double click goes to 2.5× there, or back to 1×;
 * - ctrl+wheel (a trackpad pinch) zooms around the pointer; a plain wheel
 *   does nothing.
 *
 * The browser does no zooming or panning of its own on the element or its
 * parent (`touch-action: none`) while this runs. Zoomed, a tap on the photo
 * goes no further than the element, and the pointer events of a pan or a
 * pinch go no further than the parent. A new `id` (the next photo) and the
 * element going both undo the zoom; going also puts back every style this
 * set. It reports `{ zoomed }` each time the photo goes past 1× or comes
 * back to it.
 */
export const ZoomPhoto = Mount.makeStream(
  'ZoomPhoto',
  { args: { id: Schema.String } },
  (node: HTMLElement, first, changes) =>
    Stream.callback<ZoomEvent>(
      Effect.fnUntraced(function* (queue) {
        // Where a pinch may start: the viewer around the photo.
        const area = node.parentElement ?? node
        let zoom = UNZOOMED
        let zoomed = false
        // Measured when a press starts: where the element's unzoomed top
        // left is on the screen, its unzoomed size, and the frame the
        // zoomed photo fills (the parent), in the element's own pixels.
        let origin: Point = { x: 0, y: 0 }
        let size = { width: 0, height: 0 }
        let frame: Box = { left: 0, top: 0, width: 0, height: 0 }
        // The fingers (or the mouse button) down, where they are on screen.
        const pointers = new Map<number, Point>()
        // Whether the press started on the photo; only those pan or tap.
        let onPhoto = false
        // What the gesture is measured from: the zoom and the fingers when
        // a finger last came or went.
        let from: { zoom: Zoom; span: Span } = {
          zoom: UNZOOMED,
          span: spanOf({ x: 0, y: 0 }, undefined),
        }
        // This press while it may still be a tap, and the last tap.
        let tap: Tap | undefined
        let lastTap: Tap | undefined
        // Whether the click that ends this press is the zoom's own.
        let swallow = false
        let cursor = ''

        const local = (point: Point): Point => ({
          x: point.x - origin.x,
          y: point.y - origin.y,
        })
        const span = (): Span => {
          const [a, b] = [...pointers.values()]
          return a === undefined
            ? spanOf({ x: 0, y: 0 }, undefined)
            : spanOf(local(a), b === undefined ? undefined : local(b))
        }
        const show = (next: Zoom, animate: boolean) => {
          zoom = next
          node.style.transition = animate ? EASE : ''
          node.style.transform = transformOf(next)
          node.style.cursor =
            next.scale > 1 ? (pointers.size > 0 ? 'grabbing' : 'grab') : cursor
          if (next.scale > 1 !== zoomed) {
            zoomed = next.scale > 1
            Queue.offerUnsafe(queue, { zoomed })
          }
        }
        const measure = () => {
          // An animation still running ends where it was going, so the box
          // is measured at `zoom`.
          node.style.transition = ''
          const box = node.getBoundingClientRect()
          origin = { x: box.left - zoom.x, y: box.top - zoom.y }
          size = {
            width: box.width / zoom.scale,
            height: box.height / zoom.scale,
          }
          const outer = area === node ? undefined : area.getBoundingClientRect()
          frame =
            outer === undefined
              ? { left: 0, top: 0, ...size }
              : {
                  left: outer.left - origin.x,
                  top: outer.top - origin.y,
                  width: outer.width,
                  height: outer.height,
                }
        }
        const restart = () => {
          from = { zoom, span: span() }
        }
        // What pressed last: a finger's double tap is timed in `up`, and
        // the `dblclick` a browser sends after it must not undo it. (Not
        // "only after a mouse": WebKitGTK's automated clicks report none.)
        let lastPointer = ''
        const down = (event: PointerEvent) => {
          lastPointer = event.pointerType
          const inside =
            event.target instanceof Node && node.contains(event.target)
          if (
            pointers.has(event.pointerId) ||
            (!inside && event.pointerType !== 'touch') ||
            (event.pointerType === 'mouse' && event.button !== 0)
          ) {
            return
          }
          if (pointers.size === 0) {
            measure()
            onPhoto = inside
            swallow = zoom.scale > 1
            tap = inside
              ? { at: event.timeStamp, x: event.clientX, y: event.clientY }
              : undefined
          } else {
            // A second finger makes a pinch, which takes every finger.
            onPhoto = true
            swallow = true
            tap = undefined
          }
          pointers.set(event.pointerId, { x: event.clientX, y: event.clientY })
          if (pointers.size > 1) {
            for (const pointerId of pointers.keys()) {
              capture(node, pointerId)
            }
          } else if (inside) {
            capture(node, event.pointerId)
          }
          restart()
          if (pointers.size > 1 || (inside && zoom.scale > 1)) {
            event.stopPropagation()
          }
          // No text selection or image drag under the mouse.
          if (event.pointerType === 'mouse') {
            event.preventDefault()
          }
          show(zoom, false)
        }
        const move = (event: PointerEvent) => {
          if (!pointers.has(event.pointerId)) {
            return
          }
          const point = { x: event.clientX, y: event.clientY }
          pointers.set(event.pointerId, point)
          if (
            tap !== undefined &&
            Math.hypot(point.x - tap.x, point.y - tap.y) > TAP_PX
          ) {
            tap = undefined
          }
          if (pointers.size < 2 && !(onPhoto && from.zoom.scale > 1)) {
            return
          }
          show(
            clampZoom(pinchZoom(from.zoom, from.span, span()), size, frame),
            false,
          )
          if (tap === undefined) {
            swallow = true
          }
          event.stopPropagation()
        }
        const up = (event: PointerEvent) => {
          if (!pointers.has(event.pointerId)) {
            return
          }
          if (pointers.size > 1 || zoom.scale > 1) {
            event.stopPropagation()
          }
          pointers.delete(event.pointerId)
          if (pointers.size > 0) {
            // One finger of a pinch lifted: the other carries on from here.
            tap = undefined
            restart()
            return
          }
          const ended =
            tap !== undefined &&
            event.type === 'pointerup' &&
            event.timeStamp - tap.at <= TAP_MS
              ? { at: tap.at, x: event.clientX, y: event.clientY }
              : undefined
          tap = undefined
          // A mouse's double click is the browser's `dblclick` (below), at
          // the system's double-click speed; a finger's double tap is timed
          // here.
          if (
            event.pointerType !== 'mouse' &&
            ended !== undefined &&
            isDoubleTap(lastTap, ended)
          ) {
            lastTap = undefined
            swallow = true
            show(clampZoom(toggleZoom(zoom, local(ended)), size, frame), true)
            return
          }
          lastTap =
            ended === undefined ? undefined : { ...ended, at: event.timeStamp }
          show(settleZoom(zoom, size, frame), true)
        }
        // The element lost a finger it held (it bubbles: the `<img>` gives
        // up a touch when the element takes it, which is no lost finger).
        const lost = (event: PointerEvent) => {
          if (event.target === node) {
            up(event)
          }
        }
        const doubleClick = (event: MouseEvent) => {
          if (pointers.size > 0 || lastPointer === 'touch') {
            return
          }
          lastTap = undefined
          event.stopPropagation()
          event.preventDefault()
          show(
            clampZoom(
              toggleZoom(zoom, local({ x: event.clientX, y: event.clientY })),
              size,
              frame,
            ),
            true,
          )
        }
        const click = (event: MouseEvent) => {
          if (swallow || zoom.scale > 1) {
            event.stopPropagation()
            event.preventDefault()
          }
          swallow = false
        }
        const wheel = (event: WheelEvent) => {
          if (!event.ctrlKey) {
            return
          }
          // Not the page's zoom.
          event.preventDefault()
          event.stopPropagation()
          measure()
          const factor = wheelFactor(event.deltaY, event.deltaMode)
          const next = zoomAround(
            zoom,
            zoom.scale * factor,
            local({ x: event.clientX, y: event.clientY }),
          )
          show(
            factor < 1 && next.scale < SNAP_BACK
              ? UNZOOMED
              : clampZoom(next, size, frame),
            false,
          )
        }
        yield* Effect.acquireRelease(
          Effect.sync(() => {
            const saved = STYLES.map(name => [name, node.style[name]] as const)
            const areaTouch = area.style.touchAction
            cursor = node.style.cursor
            node.style.touchAction = 'none'
            node.style.transformOrigin = '0 0'
            area.style.touchAction = 'none'
            area.addEventListener('pointerdown', down)
            area.addEventListener('pointermove', move)
            area.addEventListener('pointerup', up)
            area.addEventListener('pointercancel', up)
            node.addEventListener('lostpointercapture', lost)
            node.addEventListener('click', click)
            node.addEventListener('dblclick', doubleClick)
            node.addEventListener('wheel', wheel, { passive: false })
            return { saved, areaTouch }
          }),
          ({ saved, areaTouch }) =>
            Effect.sync(() => {
              area.removeEventListener('pointerdown', down)
              area.removeEventListener('pointermove', move)
              area.removeEventListener('pointerup', up)
              area.removeEventListener('pointercancel', up)
              node.removeEventListener('lostpointercapture', lost)
              node.removeEventListener('click', click)
              node.removeEventListener('dblclick', doubleClick)
              node.removeEventListener('wheel', wheel)
              area.style.touchAction = areaTouch
              for (const [name, value] of saved) {
                node.style[name] = value
              }
            }),
        )
        let id = first.id
        yield* Stream.runForEach(changes, next =>
          Effect.sync(() => {
            if (next.id === id) {
              return
            }
            id = next.id
            pointers.clear()
            tap = undefined
            lastTap = undefined
            show(UNZOOMED, false)
          }),
        ).pipe(Effect.forkScoped)
      }),
    ),
)
