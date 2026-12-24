/**
 * What is done to a photo before it is sent (mediaEditor.ts): turned,
 * mirrored, cropped, drawn and written on. The picked file is never changed;
 * the edits are kept beside it, so each can be taken back, and painted into
 * a new file once the person is done.
 *
 * Marks are kept in fractions of the untouched picture, so they stay where
 * they were put however it is turned or cropped after.
 */
import * as Schema from 'effect/Schema'

import { t } from './words'

const Point = Schema.Struct({ x: Schema.Number, y: Schema.Number })
export type Point = typeof Point.Type

/** In fractions of the turned picture. */
export const Crop = Schema.Struct({
  x: Schema.Number,
  y: Schema.Number,
  width: Schema.Number,
  height: Schema.Number,
})
export type Crop = typeof Crop.Type

const Way = {
  // Quarter turns, clockwise.
  turns: Schema.Number,
  mirrored: Schema.Boolean,
}

/** How the picture is held. */
export type Way = { readonly turns: number; readonly mirrored: boolean }

export const Mark = Schema.Union([
  Schema.Struct({
    kind: Schema.Literal('line'),
    points: Schema.Array(Point),
    colour: Schema.String,
    // Fractions of the picture's shorter side.
    size: Schema.Number,
  }),
  Schema.Struct({
    kind: Schema.Literal('text'),
    text: Schema.String,
    at: Point,
    colour: Schema.String,
    size: Schema.Number,
    // As the picture was held when it was written: it was upright then.
    ...Way,
  }),
])
export type Mark = typeof Mark.Type

export const PictureEdit = Schema.Struct({
  ...Way,
  crop: Crop,
  marks: Schema.Array(Mark),
})
export type PictureEdit = typeof PictureEdit.Type

export const WHOLE: Crop = { x: 0, y: 0, width: 1, height: 1 }

export const untouched: PictureEdit = {
  turns: 0,
  mirrored: false,
  crop: WHOLE,
  marks: [],
}

export const isUntouched = (edit: PictureEdit): boolean =>
  edit.turns === 0 &&
  !edit.mirrored &&
  edit.marks.length === 0 &&
  edit.crop.width === 1 &&
  edit.crop.height === 1

/** Where a point of the untouched picture is on the turned one. */
export const toShown = ({ turns, mirrored }: Way, { x, y }: Point): Point => {
  const u = mirrored ? 1 - x : x
  return (
    [
      { x: u, y },
      { x: 1 - y, y: u },
      { x: 1 - u, y: 1 - y },
      { x: y, y: 1 - u },
    ][turns % 4] ?? { x: u, y }
  )
}

/** Where a point of the turned picture is on the untouched one. */
export const toPicture = ({ turns, mirrored }: Way, { x, y }: Point): Point => {
  const back = [
    { x, y },
    { x: y, y: 1 - x },
    { x: 1 - x, y: 1 - y },
    { x: 1 - y, y: x },
  ][turns % 4] ?? { x, y }
  return mirrored ? { x: 1 - back.x, y: back.y } : back
}

/** A quarter turn clockwise; the crop turns along. */
export const turned = (edit: PictureEdit): PictureEdit => ({
  ...edit,
  turns: (edit.turns + 1) % 4,
  crop: {
    x: 1 - edit.crop.y - edit.crop.height,
    y: edit.crop.x,
    width: edit.crop.height,
    height: edit.crop.width,
  },
})

/** Left and right swapped as it shows, however it is turned. */
export const mirrored = (edit: PictureEdit): PictureEdit => ({
  ...edit,
  // Mirroring a picture on its side is mirroring it, then turning it round.
  mirrored: !edit.mirrored,
  turns: (4 - edit.turns) % 4,
  crop: { ...edit.crop, x: 1 - edit.crop.x - edit.crop.width },
})

/** The turned picture's size. */
export const shownSize = (
  { turns }: Way,
  size: { readonly width: number; readonly height: number },
) => (turns % 2 === 0 ? size : { width: size.height, height: size.width })

// The smallest crop: a twentieth of each side.
const LEAST = 0.05

const within = (value: number, least: number, most: number): number =>
  Math.min(most, Math.max(least, value))

/** What of the crop a press takes hold of: a side or corner, or all. */
export type Hold = { readonly x: -1 | 0 | 1; readonly y: -1 | 0 | 1 }

/** The part of the crop near `at`, `reach` away at most; none outside it. */
export const holdAt = (
  crop: Crop,
  at: Point,
  reach: Point,
): Hold | undefined => {
  const side = (value: number, from: number, to: number, near: number) =>
    value < from - near || value > to + near
      ? undefined
      : value < from + Math.min(near, (to - from) / 3)
        ? -1
        : value > to - Math.min(near, (to - from) / 3)
          ? 1
          : 0
  const x = side(at.x, crop.x, crop.x + crop.width, reach.x)
  const y = side(at.y, crop.y, crop.y + crop.height, reach.y)
  return x === undefined || y === undefined ? undefined : { x, y }
}

/**
 * The crop after its `hold` was dragged by `by`. `ratio`: its width over its
 * height, both as fractions, to be kept; none for any shape.
 */
export const dragged = (
  crop: Crop,
  hold: Hold,
  by: Point,
  ratio?: number,
): Crop => {
  if (hold.x === 0 && hold.y === 0) {
    return {
      ...crop,
      x: within(crop.x + by.x, 0, 1 - crop.width),
      y: within(crop.y + by.y, 0, 1 - crop.height),
    }
  }
  const right = crop.x + crop.width
  const bottom = crop.y + crop.height
  const left = hold.x === -1 ? within(crop.x + by.x, 0, right - LEAST) : crop.x
  const top = hold.y === -1 ? within(crop.y + by.y, 0, bottom - LEAST) : crop.y
  const free = {
    x: left,
    y: top,
    width:
      (hold.x === 1 ? within(right + by.x, left + LEAST, 1) : right) - left,
    height:
      (hold.y === 1 ? within(bottom + by.y, top + LEAST, 1) : bottom) - top,
  }
  return ratio === undefined ? free : shaped(free, ratio, hold)
}

/** The largest crop of `ratio` within `crop`, at the corner held still. */
export const shaped = (
  crop: Crop,
  ratio: number,
  hold: Hold = { x: 0, y: 0 },
): Crop => {
  const width = Math.min(crop.width, crop.height * ratio)
  const height = width / ratio
  const place = (from: number, all: number, own: number, side: number) =>
    from + ((all - own) * (side === 0 ? 1 : side === 1 ? 0 : 2)) / 2
  return {
    x: place(crop.x, crop.width, width, hold.x),
    y: place(crop.y, crop.height, height, hold.y),
    width,
    height,
  }
}

type Pen = Pick<
  CanvasRenderingContext2D,
  | 'save'
  | 'restore'
  | 'scale'
  | 'translate'
  | 'rotate'
  | 'drawImage'
  | 'beginPath'
  | 'moveTo'
  | 'lineTo'
  | 'stroke'
  | 'fillText'
  | 'strokeText'
  | 'strokeStyle'
  | 'fillStyle'
  | 'lineWidth'
  | 'lineCap'
  | 'lineJoin'
  | 'font'
  | 'textAlign'
  | 'textBaseline'
>

/** A text's lines are this many of its size apart. */
const LINE_HEIGHT = 1.2

const drawMark = (
  pen: Pen,
  mark: Mark,
  size: { readonly width: number; readonly height: number },
) => {
  const thick = mark.size * Math.min(size.width, size.height)
  if (mark.kind === 'line') {
    const [first, ...rest] = mark.points
    if (first === undefined) {
      return
    }
    pen.strokeStyle = mark.colour
    pen.lineWidth = thick
    pen.lineCap = 'round'
    pen.lineJoin = 'round'
    pen.beginPath()
    pen.moveTo(first.x * size.width, first.y * size.height)
    // A tap is a dot.
    for (const point of rest.length === 0 ? [first] : rest) {
      pen.lineTo(point.x * size.width, point.y * size.height)
    }
    pen.stroke()
    return
  }
  pen.save()
  pen.translate(mark.at.x * size.width, mark.at.y * size.height)
  pen.scale(mark.mirrored ? -1 : 1, 1)
  pen.rotate((-mark.turns * Math.PI) / 2)
  pen.font = `600 ${thick}px system-ui, sans-serif`
  pen.textAlign = 'center'
  pen.textBaseline = 'middle'
  pen.lineJoin = 'round'
  pen.lineWidth = thick / 8
  // Read on any ground: dark round light letters, light round dark ones.
  pen.strokeStyle = mark.colour === '#000000' ? '#ffffff' : '#000000'
  pen.fillStyle = mark.colour
  const lines = mark.text.split('\n')
  lines.forEach((line, index) => {
    const y = (index - (lines.length - 1) / 2) * thick * LINE_HEIGHT
    pen.strokeText(line, 0, y)
    pen.fillText(line, 0, y)
  })
  pen.restore()
}

/**
 * Paints the picture with its edits: what is within `crop`, `scale` pixels
 * for each of the picture's.
 */
export const paint = (
  pen: Pen,
  picture: CanvasImageSource,
  size: { readonly width: number; readonly height: number },
  edit: PictureEdit,
  crop: Crop,
  scale: number,
): void => {
  const shown = shownSize(edit, size)
  pen.save()
  pen.scale(scale, scale)
  pen.translate(-crop.x * shown.width, -crop.y * shown.height)
  pen.translate(shown.width / 2, shown.height / 2)
  pen.rotate((edit.turns * Math.PI) / 2)
  pen.scale(edit.mirrored ? -1 : 1, 1)
  pen.translate(-size.width / 2, -size.height / 2)
  pen.drawImage(picture, 0, 0, size.width, size.height)
  for (const mark of edit.marks) {
    drawMark(pen, mark, size)
  }
  pen.restore()
}

// Larger ones no canvas holds on every phone.
const MOST_PIXELS = 24_000_000

/** The size of the file an edit makes, and its scale. */
export const madeSize = (
  size: { readonly width: number; readonly height: number },
  edit: PictureEdit,
) => {
  const shown = shownSize(edit, size)
  const width = shown.width * edit.crop.width
  const height = shown.height * edit.crop.height
  const scale = Math.min(1, Math.sqrt(MOST_PIXELS / (width * height)))
  return {
    width: Math.max(1, Math.round(width * scale)),
    height: Math.max(1, Math.round(height * scale)),
    scale,
  }
}

/** A new file with the edits; the picked one is as it was. */
export const editedPicture = async (
  file: File,
  edit: PictureEdit,
): Promise<File> => {
  const url = URL.createObjectURL(file)
  try {
    const picture = new Image()
    picture.src = url
    await picture.decode()
    const size = { width: picture.naturalWidth, height: picture.naturalHeight }
    const made = madeSize(size, edit)
    const canvas = document.createElement('canvas')
    canvas.width = made.width
    canvas.height = made.height
    const pen = canvas.getContext('2d')
    if (pen === null) {
      throw new Error(t('The photo cannot be edited here'))
    }
    // A drawing stays sharp and keeps what is see-through.
    const type = file.type === 'image/png' ? 'image/png' : 'image/jpeg'
    paint(pen, picture, size, edit, edit.crop, made.scale)
    const blob = await new Promise<Blob | null>(resolve =>
      canvas.toBlob(resolve, type, 0.92),
    )
    if (blob === null) {
      throw new Error(t('The edited photo could not be made'))
    }
    const name = file.name.replace(/\.[^.]*$/, '')
    return new File([blob], `${name}.${type === 'image/png' ? 'png' : 'jpg'}`, {
      type,
    })
  } finally {
    URL.revokeObjectURL(url)
  }
}
