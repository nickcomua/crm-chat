import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { Mount, UiSchema } from 'effect/ui'
import { BrowserHost, Html } from 'effect/ui/html'
import { describe, expect, it } from 'vitest'

import {
  UNZOOMED,
  type Zoom,
  ZoomPhoto,
  clampScale,
  clampZoom,
  isDoubleTap,
  pinchZoom,
  settleZoom,
  spanOf,
  toggleZoom,
  transformOf,
  wheelFactor,
  zoomAround,
} from './viewerZoom'

// A phone-sized viewer, 400 by 800, with a landscape photo across its width
// in the middle: 400 by 300, its top at 250. In the photo's own pixels the
// viewer starts 250 above it.
const PHOTO = { width: 400, height: 300 }
const VIEWER = { left: 0, top: -250, width: 400, height: 800 }

const expectZoom = (actual: Zoom, expected: Zoom) => {
  expect(actual.scale).toBeCloseTo(expected.scale)
  expect(actual.x).toBeCloseTo(expected.x)
  expect(actual.y).toBeCloseTo(expected.y)
}

describe('the zoom maths', () => {
  it('keeps the scale between 1× and 4×', () => {
    expect(clampScale(0.5)).toBe(1)
    expect(clampScale(2)).toBe(2)
    expect(clampScale(9)).toBe(4)
  })

  it('zooms around a point, which stays where it was', () => {
    const point = { x: 120, y: 80 }
    const start = { scale: 1.5, x: -30, y: -10 }
    const zoomed = zoomAround(start, 3, point)
    // What was under the point (in the photo's unzoomed pixels) still is.
    const under = (zoom: Zoom) => ({
      x: (point.x - zoom.x) / zoom.scale,
      y: (point.y - zoom.y) / zoom.scale,
    })
    expect(zoomed.scale).toBe(3)
    expect(under(zoomed).x).toBeCloseTo(under(start).x)
    expect(under(zoomed).y).toBeCloseTo(under(start).y)
    expect(zoomAround(start, 10, point).scale).toBe(4)
  })

  it('pinches: spreading zooms around the fingers, and they carry it', () => {
    const from = spanOf({ x: 150, y: 150 }, { x: 250, y: 150 })
    expect(from).toEqual({ centre: { x: 200, y: 150 }, distance: 100 })
    // Twice as far apart: 2× around the point between them.
    expectZoom(
      pinchZoom(UNZOOMED, from, spanOf({ x: 100, y: 150 }, { x: 300, y: 150 })),
      { scale: 2, x: -200, y: -150 },
    )
    // As far apart, both 30 lower: moved, not zoomed.
    expectZoom(
      pinchZoom(
        { scale: 2, x: -200, y: -150 },
        from,
        spanOf({ x: 150, y: 180 }, { x: 250, y: 180 }),
      ),
      { scale: 2, x: -200, y: -120 },
    )
    // One finger has no spread: it drags.
    expectZoom(
      pinchZoom(
        { scale: 2, x: -200, y: -150 },
        spanOf({ x: 10, y: 10 }, undefined),
        spanOf({ x: 60, y: 0 }, undefined),
      ),
      { scale: 2, x: -150, y: -160 },
    )
  })

  it('keeps the zoomed photo over the viewer, centred where it fits', () => {
    // Unzoomed, nothing moves.
    expect(clampZoom({ scale: 1, x: 40, y: 40 }, PHOTO, VIEWER)).toEqual(
      UNZOOMED,
    )
    // 2×: 800 wide, so its edges stay outside the viewer's 0 to 400; 600
    // high, under the viewer's 800, so it stays centred on its place.
    expectZoom(clampZoom({ scale: 2, x: 100, y: 500 }, PHOTO, VIEWER), {
      scale: 2,
      x: 0,
      y: -150,
    })
    expectZoom(clampZoom({ scale: 2, x: -900, y: -900 }, PHOTO, VIEWER), {
      scale: 2,
      x: -400,
      y: -150,
    })
    // 4×: 1200 high, so it may move up and down, but not past the edges.
    expectZoom(clampZoom({ scale: 4, x: -600, y: 0 }, PHOTO, VIEWER), {
      scale: 4,
      x: -600,
      y: -250,
    })
    expectZoom(clampZoom({ scale: 4, x: -600, y: -2000 }, PHOTO, VIEWER), {
      scale: 4,
      x: -600,
      y: -650,
    })
  })

  it('springs back to 1× when let go barely zoomed', () => {
    expect(settleZoom({ scale: 1.04, x: -5, y: -3 }, PHOTO, VIEWER)).toEqual(
      UNZOOMED,
    )
    expectZoom(settleZoom({ scale: 1.5, x: 50, y: 0 }, PHOTO, VIEWER), {
      scale: 1.5,
      x: 0,
      y: -75,
    })
  })

  it('a double tap zooms to 2.5× where it was, and back to 1×', () => {
    expectZoom(toggleZoom(UNZOOMED, { x: 100, y: 50 }), {
      scale: 2.5,
      x: -150,
      y: -75,
    })
    expect(toggleZoom({ scale: 3, x: -10, y: -10 }, { x: 0, y: 0 })).toEqual(
      UNZOOMED,
    )
  })

  it('two taps are a double tap only when close in time and place', () => {
    const first = { at: 1000, x: 100, y: 100 }
    expect(isDoubleTap(first, { at: 1200, x: 110, y: 95 })).toBe(true)
    expect(isDoubleTap(first, { at: 1400, x: 100, y: 100 })).toBe(false)
    expect(isDoubleTap(first, { at: 1100, x: 160, y: 100 })).toBe(false)
    expect(isDoubleTap(undefined, first)).toBe(false)
  })

  it('ctrl+wheel up zooms in, down zooms out, a notch by about a third', () => {
    expect(wheelFactor(-4, 0)).toBeCloseTo(Math.exp(0.04))
    expect(wheelFactor(100, 0)).toBeCloseTo(Math.exp(-0.3))
    expect(wheelFactor(-100, 0)).toBeCloseTo(Math.exp(0.3))
    // Firefox counts lines: 3 lines are 48 pixels.
    expect(wheelFactor(1, 1)).toBeCloseTo(Math.exp(-0.16))
  })

  it('writes the zoom as a transform, and nothing when unzoomed', () => {
    expect(transformOf(UNZOOMED)).toBe('')
    expect(transformOf({ scale: 2, x: -200, y: -150 })).toBe(
      'translate(-200px, -150px) scale(2)',
    )
  })
})

// A viewer with a photo stage, the way the media viewer holds a photo.
const ZoomTestMessage = UiSchema.TaggedEnum({
  ChangedZoom: { zoomed: Schema.Boolean },
})

const ZoomTest = Html.component({
  name: 'ZoomTest',
  props: Schema.Struct({ id: Schema.String }),
  model: Schema.Struct({ zoomed: Schema.Boolean }),
  message: ZoomTestMessage,
}).make({
  init: () => ({ zoomed: false }),
  update: {
    ChangedZoom: ($, { zoomed }) => $.evolve({ zoomed }),
  },
  view: h =>
    h.div.class('viewer').children(
      h.div
        .class('stage')
        .onMount(
          ZoomPhoto({ id: h.props.id }).pipe(
            Mount.map(({ zoomed }) => ZoomTestMessage.ChangedZoom({ zoomed })),
          ),
        )
        .children(h.img.attrs({ src: 'photo.jpg', alt: 'Photo' })),
    ),
})

const settle = Effect.promise(
  () => new Promise<void>(resolve => setTimeout(resolve, 10)),
)

/** The zoom the stage shows, read back from its transform. */
const zoomOf = (element: HTMLElement): Zoom => {
  const match =
    /translate\((\S+)px, (\S+)px\) scale\((\S+)\)/.exec(
      element.style.transform,
    ) ?? undefined
  return match === undefined
    ? UNZOOMED
    : {
        x: Number(match[1]),
        y: Number(match[2]),
        scale: Number(match[3]),
      }
}

/**
 * Mounts the viewer, lays it out (happy-dom has no layout: the stage's box
 * follows its transform, as a browser's would), runs `body` on it, then
 * removes it.
 */
const withViewer = (
  body: (parts: {
    readonly viewer: HTMLElement
    readonly stage: HTMLElement
    readonly photo: HTMLElement
    readonly zoomed: () => boolean | undefined
    readonly setId: (id: string) => void
  }) => Effect.Effect<void>,
) => {
  const container = document.createElement('div')
  document.body.append(container)
  let stage: HTMLElement | undefined
  return Effect.gen(function* () {
    const root = yield* BrowserHost.mountEffect(
      ZoomTest,
      { id: 'a' },
      container,
      { head: false },
    )
    yield* settle
    const viewer = container.querySelector<HTMLElement>('.viewer')!
    stage = container.querySelector<HTMLElement>('.stage')!
    const photo = stage.querySelector<HTMLElement>('img')!
    viewer.getBoundingClientRect = () => new DOMRect(0, 0, 400, 800)
    const shown = stage
    shown.getBoundingClientRect = () => {
      const zoom = zoomOf(shown)
      return new DOMRect(
        zoom.x,
        250 + zoom.y,
        PHOTO.width * zoom.scale,
        PHOTO.height * zoom.scale,
      )
    }
    yield* body({
      viewer,
      stage,
      photo,
      zoomed: () => root.model()?.zoomed,
      setId: id => root.setProps({ id }),
    })
  }).pipe(
    Effect.scoped,
    Effect.map(() => {
      container.remove()
      return stage!
    }),
    Effect.runPromise,
  )
}

const pointer = (
  target: Element,
  type: 'pointerdown' | 'pointermove' | 'pointerup',
  pointerId: number,
  x: number,
  y: number,
  pointerType = 'touch',
) =>
  target.dispatchEvent(
    new PointerEvent(type, {
      bubbles: true,
      cancelable: true,
      pointerId,
      pointerType,
      button: type === 'pointermove' ? -1 : 0,
      clientX: x,
      clientY: y,
    }),
  )

// happy-dom's WheelEvent is no MouseEvent: it has no keys or position, so
// they are set here, at (200, 400).
const wheel = (target: Element, ctrlKey: boolean, deltaY: number) => {
  const event = new WheelEvent('wheel', {
    bubbles: true,
    cancelable: true,
    deltaY,
  })
  Object.defineProperty(event, 'ctrlKey', { value: ctrlKey })
  Object.defineProperty(event, 'clientX', { value: 200 })
  Object.defineProperty(event, 'clientY', { value: 400 })
  target.dispatchEvent(event)
  return event
}

const tap = (target: Element, x: number, y: number, pointerType = 'touch') => {
  pointer(target, 'pointerdown', 9, x, y, pointerType)
  pointer(target, 'pointerup', 9, x, y, pointerType)
}

describe('zooming a photo in the viewer', () => {
  it('pinches, pans to the edge, springs back, and undoes it all when gone', async () => {
    // What reaches past the viewer.
    const leaked: Array<string> = []
    const listen = (event: Event) => leaked.push(event.type)
    for (const type of ['pointermove', 'click']) {
      document.body.addEventListener(type, listen)
    }
    const stage = await withViewer(({ viewer, stage, photo, zoomed }) =>
      Effect.gen(function* () {
        expect(stage.style.touchAction).toBe('none')
        expect(viewer.style.touchAction).toBe('none')
        expect(stage.style.transformOrigin).toBe('0 0')

        // One finger on the photo, the second off it, on the viewer.
        pointer(photo, 'pointerdown', 1, 150, 400)
        pointer(viewer, 'pointerdown', 2, 250, 400)
        pointer(stage, 'pointermove', 1, 100, 400)
        pointer(stage, 'pointermove', 2, 300, 400)
        expectZoom(zoomOf(stage), { scale: 2, x: -200, y: -150 })
        pointer(stage, 'pointerup', 1, 100, 400)
        pointer(stage, 'pointerup', 2, 300, 400)
        expectZoom(zoomOf(stage), { scale: 2, x: -200, y: -150 })
        yield* settle
        expect(zoomed()).toBe(true)

        // Zoomed, one finger drags it, but not past its left edge.
        pointer(photo, 'pointerdown', 3, 200, 400)
        pointer(stage, 'pointermove', 3, 350, 400)
        expectZoom(zoomOf(stage), { scale: 2, x: -50, y: -150 })
        pointer(stage, 'pointermove', 3, 600, 380)
        expectZoom(zoomOf(stage), { scale: 2, x: 0, y: -150 })
        pointer(stage, 'pointerup', 3, 600, 380)

        // A tap on the zoomed photo is the zoom's own.
        const click = new MouseEvent('click', {
          bubbles: true,
          cancelable: true,
        })
        photo.dispatchEvent(click)
        expect(click.defaultPrevented).toBe(true)

        // Pinched back to 1.04×, it springs back to 1× when let go.
        pointer(photo, 'pointerdown', 4, 100, 400)
        pointer(photo, 'pointerdown', 5, 300, 400)
        pointer(stage, 'pointermove', 4, 148, 400)
        pointer(stage, 'pointermove', 5, 252, 400)
        expect(zoomOf(stage).scale).toBeCloseTo(1.04)
        pointer(stage, 'pointerup', 4, 148, 400)
        pointer(stage, 'pointerup', 5, 252, 400)
        expect(stage.style.transform).toBe('')
        yield* settle
        expect(zoomed()).toBe(false)

        // Unzoomed, one finger moves nothing and its tap goes on as usual.
        pointer(photo, 'pointerdown', 6, 200, 400)
        pointer(stage, 'pointermove', 6, 300, 400)
        pointer(stage, 'pointerup', 6, 300, 400)
        expect(stage.style.transform).toBe('')
        photo.dispatchEvent(new MouseEvent('click', { bubbles: true }))
      }),
    )
    for (const type of ['pointermove', 'click']) {
      document.body.removeEventListener(type, listen)
    }
    // Only the unzoomed finger's move and tap got past the viewer.
    expect(leaked).toEqual(['pointermove', 'click'])
    expect(stage.getAttribute('style') ?? '').toBe('')
  })

  // Two quick clicks of a mouse, as the browser reports them: two taps,
  // then `dblclick`. Timed taps alone do not zoom for a mouse.
  const doubleClick = (target: Element, x: number, y: number) => {
    tap(target, x, y, 'mouse')
    tap(target, x, y, 'mouse')
    target.dispatchEvent(
      new MouseEvent('dblclick', {
        bubbles: true,
        cancelable: true,
        clientX: x,
        clientY: y,
      }),
    )
  }

  it('a double click zooms to 2.5× there and back; ctrl+wheel zooms, a plain wheel does not', async () => {
    await withViewer(({ stage, photo, zoomed }) =>
      Effect.gen(function* () {
        // At (100, 300) on screen: (100, 50) on the photo. A mouse's
        // double click is the browser's `dblclick`, at the system's speed.
        doubleClick(photo, 100, 300)
        // 1000 by 750: its edges past the viewer's sides, centred up and
        // down.
        expectZoom(zoomOf(stage), { scale: 2.5, x: -150, y: -225 })
        expect(stage.style.transition).toBe('transform 0.2s ease-out')
        yield* settle
        expect(zoomed()).toBe(true)
        doubleClick(photo, 100, 300)
        expect(stage.style.transform).toBe('')

        const plain = wheel(photo, false, -100)
        expect(plain.defaultPrevented).toBe(false)
        expect(stage.style.transform).toBe('')

        const pinch = wheel(photo, true, -30)
        expect(pinch.defaultPrevented).toBe(true)
        const scale = Math.exp(0.3)
        expectZoom(zoomOf(stage), {
          scale,
          x: 200 - 200 * scale,
          y: 150 - 150 * scale,
        })
      }),
    )
  })

  it("a finger's double tap is not undone by the dblclick the browser sends after it", async () => {
    // Chrome on Android follows a double tap with a `dblclick`.
    const compat = (target: Element) =>
      target.dispatchEvent(
        new MouseEvent('dblclick', {
          bubbles: true,
          cancelable: true,
          clientX: 100,
          clientY: 300,
        }),
      )
    await withViewer(({ stage, photo, zoomed }) =>
      Effect.gen(function* () {
        tap(photo, 100, 300)
        tap(photo, 100, 300)
        compat(photo)
        expect(zoomOf(stage).scale).toBe(2.5)
        yield* settle
        expect(zoomed()).toBe(true)
        tap(photo, 100, 300)
        tap(photo, 100, 300)
        compat(photo)
        expect(stage.style.transform).toBe('')
      }),
    )
  })

  it('the next photo starts unzoomed', async () => {
    await withViewer(({ stage, photo, zoomed, setId }) =>
      Effect.gen(function* () {
        tap(photo, 200, 400)
        tap(photo, 200, 400)
        expect(zoomOf(stage).scale).toBe(2.5)
        yield* settle
        expect(zoomed()).toBe(true)
        setId('b')
        yield* settle
        expect(stage.style.transform).toBe('')
        expect(zoomed()).toBe(false)
        // Still zooms after.
        tap(photo, 200, 400)
        tap(photo, 200, 400)
        expect(zoomOf(stage).scale).toBe(2.5)
      }),
    )
  })
})
