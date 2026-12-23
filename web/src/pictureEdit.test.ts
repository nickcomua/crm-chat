import { expect, test } from 'vitest'

import {
  WHOLE,
  dragged,
  holdAt,
  isUntouched,
  madeSize,
  mirrored,
  shaped,
  toPicture,
  toShown,
  turned,
  untouched,
} from './pictureEdit'

const near = (
  a: { readonly x: number; readonly y: number },
  b: { readonly x: number; readonly y: number },
) => {
  expect(a.x).toBeCloseTo(b.x)
  expect(a.y).toBeCloseTo(b.y)
}

const at = { x: 0.2, y: 0.1 }

test('a point is found again however the picture is held', () => {
  for (const turns of [0, 1, 2, 3]) {
    for (const flip of [false, true]) {
      const way = { turns, mirrored: flip }
      near(toPicture(way, toShown(way, at)), at)
    }
  }
})

test('a turn is clockwise, and four of them are none', () => {
  // The top left corner goes to the top right.
  near(toShown(turned(untouched), { x: 0, y: 0 }), { x: 1, y: 0 })
  const crop = { x: 0.1, y: 0.2, width: 0.3, height: 0.4 }
  const once = turned({ ...untouched, crop })
  expect(once.crop.width).toBe(0.4)
  // What the crop's corner shows is the same part of the picture.
  near(
    toPicture(once, { x: once.crop.x + once.crop.width, y: once.crop.y }),
    crop,
  )
  const four = turned(turned(turned(once)))
  expect(four.turns).toBe(0)
  near(four.crop, crop)
})

test('mirrored, left and right swap as it shows, on its side too', () => {
  for (const before of [untouched, turned(untouched)]) {
    const seen = toShown(before, at)
    near(toShown(mirrored(before), at), { x: 1 - seen.x, y: seen.y })
  }
  expect(isUntouched(mirrored(mirrored(untouched)))).toBe(true)
})

test('a crop is dragged by its sides, its corners and its middle, never out', () => {
  const crop = { x: 0.2, y: 0.2, width: 0.6, height: 0.6 }
  const reach = { x: 0.05, y: 0.05 }
  expect(holdAt(crop, { x: 0.2, y: 0.2 }, reach)).toEqual({ x: -1, y: -1 })
  expect(holdAt(crop, { x: 0.82, y: 0.5 }, reach)).toEqual({ x: 1, y: 0 })
  expect(holdAt(crop, { x: 0.5, y: 0.5 }, reach)).toEqual({ x: 0, y: 0 })
  expect(holdAt(crop, { x: 0.05, y: 0.5 }, reach)).toBeUndefined()
  near(dragged(crop, { x: 0, y: 0 }, { x: 1, y: -1 }), { x: 0.4, y: 0 })
  const wide = dragged(crop, { x: 1, y: 0 }, { x: 5, y: 0 })
  expect(wide.x + wide.width).toBeCloseTo(1)
  expect(dragged(crop, { x: 1, y: 1 }, { x: -5, y: -5 }).width).toBeGreaterThan(
    0,
  )
  const kept = dragged(crop, { x: -1, y: -1 }, { x: 0.2, y: 0 }, 1)
  expect(kept.width).toBeCloseTo(kept.height)
  // The corner across from the one dragged stays.
  near({ x: kept.x + kept.width, y: kept.y + kept.height }, { x: 0.8, y: 0.8 })
})

test('a shape is the largest in the middle', () => {
  expect(shaped(WHOLE, 2)).toEqual({ x: 0, y: 0.25, width: 1, height: 0.5 })
})

test('the file made has the crop’s size, and one no phone holds is made smaller', () => {
  const edit = turned({
    ...untouched,
    crop: { x: 0, y: 0, width: 0.5, height: 1 },
  })
  expect(madeSize({ width: 400, height: 300 }, edit)).toEqual({
    width: 300,
    height: 200,
    scale: 1,
  })
  const large = madeSize({ width: 12_000, height: 9_000 }, untouched)
  expect(large.width * large.height).toBeLessThan(24_100_000)
})
