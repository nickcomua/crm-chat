/** The dialog, Commands, mounts and updates of `mediaEditor.ts`. */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Queue from 'effect/Queue'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Command, type Component, Mount } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { mirrorIcon, turnIcon, undoIcon } from './icons'
import type { Model } from './main'
import {
  COLOURS,
  type MediaEditor,
  SHAPES,
  Tool,
  VideoEdit,
} from './mediaEditor'
import { factsOf, setCover } from './mediaFacts'
import { STANDS_IN } from './mediaOpening'
import { Message } from './message'
import { nearestKey, readMovie, trimmed } from './mp4Trim'
import {
  type Crop,
  type Hold,
  type Mark,
  PictureEdit,
  WHOLE,
  dragged,
  editedPicture,
  holdAt,
  isUntouched,
  mirrored,
  paint,
  shaped,
  shownSize,
  toPicture,
  toShown,
  turned,
  untouched,
} from './pictureEdit'
import type { SendItem } from './sendPreview'
import { DropPictures } from './sendPreviewView'
import { SIDE_SCROLL } from './sideScroll'
import { silent } from './webKitGtk'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Point = { readonly x: number; readonly y: number }
type PictureEditor = Extract<MediaEditor['what'], { readonly kind: 'picture' }>
type VideoEditor = Extract<MediaEditor['what'], { readonly kind: 'video' }>

// A line's thickness, and a text's height, in fractions of the photo's
// shorter side, for each step of the slider.
const LINE = 0.004
const LETTERS = 0.02
const MOST_THICK = 10

// Commands

const pictureOf = async (
  file: File,
  edit: PictureEdit,
): Promise<PictureEditor> => {
  const { width, height } = await factsOf(file).size
  if (width === 0 || height === 0) {
    throw new Error(t('This photo cannot be edited here'))
  }
  return {
    kind: 'picture',
    width,
    height,
    edit,
    past: [],
    tool: 'crop',
    shape: 'Free',
    colour: COLOURS[2].value,
    thickness: 3,
    text: '',
  }
}

const videoOf = async (
  file: File,
  edit: VideoEdit | undefined,
): Promise<VideoEditor> => {
  // One of another format can still be given its cover.
  const movie = await readMovie(file).catch(() => undefined)
  const duration = movie?.duration ?? (await factsOf(file).size).duration
  if (duration <= 0) {
    throw new Error(t('This video cannot be edited here'))
  }
  const kept = edit ?? {
    from: 0,
    to: duration,
    cover: Math.min(0.5, duration / 2),
  }
  return {
    kind: 'video',
    duration,
    keys: movie?.keys ?? [],
    edit: kept,
    at: kept.cover,
  }
}

const failure = (error: unknown, otherwise: string): string =>
  error instanceof Error && error.message !== '' ? error.message : otherwise

export const OpenMediaEditor = Command.make(
  'OpenMediaEditor',
  {
    args: {
      key: Schema.Number,
      file: Schema.instanceOf(File),
      video: Schema.Boolean,
      picture: Schema.optional(PictureEdit),
      trim: Schema.optional(VideoEdit),
    },
  },
  ({ key, file, video, picture, trim }) =>
    Effect.promise(async () => {
      const url = URL.createObjectURL(file)
      try {
        const what = video
          ? await videoOf(file, trim)
          : await pictureOf(file, picture ?? untouched)
        return Message.OpenedMediaEditor({
          editor: { key, file, url, what, working: false, error: '' },
        })
      } catch (error) {
        URL.revokeObjectURL(url)
        return Message.FailedMediaEditor({
          error: failure(error, t('This cannot be edited here')),
        })
      }
    }),
)

/** The video with what is kept of it, and its cover. */
const editedVideo = async (
  file: File,
  duration: number,
  edit: VideoEdit,
): Promise<File> => {
  const whole = edit.from === 0 && edit.to === duration
  const made = whole
    ? // A file of its own, which shares the picked one's bytes: the cover is
      // of this sending only.
      new File([file], file.name, { type: file.type })
    : await trimmed(file, edit.from, edit.to)
  setCover(made, edit.cover - edit.from)
  return made
}

/** Makes the file that is sent in the picked one's place. */
export const MakeEditedMedia = Command.make(
  'MakeEditedMedia',
  {
    args: {
      key: Schema.Number,
      file: Schema.instanceOf(File),
      duration: Schema.Number,
      picture: Schema.optional(PictureEdit),
      video: Schema.optional(VideoEdit),
    },
  },
  ({ key, file, duration, picture, video }) =>
    Effect.promise(async () => {
      try {
        const made =
          video !== undefined
            ? await editedVideo(file, duration, video)
            : picture === undefined || isUntouched(picture)
              ? file
              : await editedPicture(file, picture)
        return Message.MadeEditedMedia({
          key,
          file: made,
          url: URL.createObjectURL(made),
          ...(picture === undefined ? {} : { picture }),
          ...(video === undefined ? {} : { video }),
        })
      } catch (error) {
        return Message.FailedMediaEditor({
          error: failure(error, t('The edited file could not be made')),
        })
      }
    }),
)

// Mounts

/** The text the point is on, the topmost first; its place among the marks. */
export const textAt = (
  marks: ReadonlyArray<Mark>,
  at: Point,
  size: { readonly width: number; readonly height: number },
): number =>
  marks.reduce((found, mark, index) => {
    if (mark.kind !== 'text') {
      return found
    }
    const high = mark.size * Math.min(size.width, size.height)
    const lines = mark.text.split('\n')
    // About as wide as its letters, and never too small for a finger.
    const wide = Math.max(...lines.map(line => line.length)) * high * 0.6
    const tall = lines.length * high * 1.2
    const sideways = mark.turns % 2 === 1
    const across = Math.max(sideways ? tall : wide, high * 2) / 2
    const down = Math.max(sideways ? wide : tall, high * 2) / 2
    return Math.abs(at.x - mark.at.x) * size.width <= across &&
      Math.abs(at.y - mark.at.y) * size.height <= down
      ? index
      : found
  }, -1)

const pictureArgs = {
  url: Schema.String,
  width: Schema.Number,
  height: Schema.Number,
  edit: PictureEdit,
  tool: Tool,
  /** The crop's width over its height, in fractions; 0 for any shape. */
  ratio: Schema.Number,
  colour: Schema.String,
  thickness: Schema.Number,
}

// How near a side of the crop a press takes hold of it.
const REACH_PX = 24

/**
 * The photo as edited, on its canvas. While a finger moves only the canvas is
 * painted, once a frame; the page hears of the change when it is let go.
 */
export const EditPicture = Mount.makeStream(
  'EditPicture',
  { args: pictureArgs },
  (canvas: HTMLCanvasElement, first, changes) =>
    Stream.callback<PictureEdit>(
      Effect.fnUntraced(function* (queue) {
        const picture = new Image()
        let current = first
        // What the press under way made of the edit.
        let moving: PictureEdit | undefined
        let press:
          | { readonly id: number; readonly at: Point; readonly hold?: Hold }
          | undefined
        let grabbed = -1
        let frame = 0

        const shown = () => shownSize(current.edit, current)
        // To crop, the whole photo is seen; to draw, what is left of it.
        const view = (): Crop =>
          current.tool === 'crop' ? WHOLE : (moving ?? current.edit).crop

        const draw = () => {
          frame = 0
          const pen = canvas.getContext('2d')
          const box = canvas.parentElement?.getBoundingClientRect()
          if (pen === null || box === undefined || !picture.complete) {
            return
          }
          const edit = moving ?? current.edit
          const seen = view()
          const wide = shown().width * seen.width
          const high = shown().height * seen.height
          const fits = Math.min(box.width / wide, box.height / high)
          const dense = globalThis.devicePixelRatio || 1
          const width = Math.max(1, Math.round(wide * fits * dense))
          const height = Math.max(1, Math.round(high * fits * dense))
          if (canvas.width !== width || canvas.height !== height) {
            canvas.width = width
            canvas.height = height
            canvas.style.width = `${width / dense}px`
            canvas.style.height = `${height / dense}px`
          }
          pen.clearRect(0, 0, width, height)
          paint(pen, picture, current, edit, seen, width / wide)
          if (current.tool === 'crop') {
            drawCrop(pen, edit.crop, width, height, dense)
          }
        }
        const soon = () => {
          if (frame === 0) {
            frame = requestAnimationFrame(draw)
          }
        }

        /** Where on the turned photo, in fractions. */
        const place = (event: PointerEvent): Point => {
          const box = canvas.getBoundingClientRect()
          const seen = view()
          return {
            x: seen.x + ((event.clientX - box.left) / box.width) * seen.width,
            y: seen.y + ((event.clientY - box.top) / box.height) * seen.height,
          }
        }
        const withMarks = (marks: ReadonlyArray<Mark>): PictureEdit => ({
          ...current.edit,
          marks,
        })

        const down = (event: PointerEvent) => {
          if (press !== undefined || event.button !== 0) {
            return
          }
          event.preventDefault()
          const at = place(event)
          const { edit, tool } = current
          if (tool === 'crop') {
            const box = canvas.getBoundingClientRect()
            const hold = holdAt(edit.crop, at, {
              x: REACH_PX / box.width,
              y: REACH_PX / box.height,
            })
            if (hold === undefined) {
              return
            }
            press = { id: event.pointerId, at, hold }
          } else if (tool === 'draw') {
            press = { id: event.pointerId, at }
            moving = withMarks([
              ...edit.marks,
              {
                kind: 'line',
                points: [toPicture(edit, at)],
                colour: current.colour,
                size: current.thickness * LINE,
              },
            ])
          } else {
            grabbed = textAt(edit.marks, toPicture(edit, at), current)
            if (grabbed < 0) {
              return
            }
            press = { id: event.pointerId, at }
          }
          canvas.setPointerCapture(event.pointerId)
          soon()
        }
        const move = (event: PointerEvent) => {
          if (press === undefined || event.pointerId !== press.id) {
            return
          }
          const { edit, tool } = current
          const at = place(event)
          if (tool === 'crop' && press.hold !== undefined) {
            moving = {
              ...edit,
              crop: dragged(
                edit.crop,
                press.hold,
                { x: at.x - press.at.x, y: at.y - press.at.y },
                current.ratio === 0 ? undefined : current.ratio,
              ),
            }
          } else if (tool === 'draw') {
            const line = moving?.marks.at(-1)
            if (moving === undefined || line?.kind !== 'line') {
              return
            }
            const points = [...line.points, toPicture(edit, at)]
            moving = withMarks([...edit.marks, { ...line, points }])
          } else if (tool === 'text') {
            const from = press.at
            moving = withMarks(
              edit.marks.map((mark, index) => {
                if (index !== grabbed || mark.kind !== 'text') {
                  return mark
                }
                const was = toShown(edit, mark.at)
                return {
                  ...mark,
                  at: toPicture(edit, {
                    x: was.x + at.x - from.x,
                    y: was.y + at.y - from.y,
                  }),
                }
              }),
            )
          }
          soon()
        }
        const up = (event: PointerEvent) => {
          if (press === undefined || event.pointerId !== press.id) {
            return
          }
          press = undefined
          const made = moving
          if (made === undefined) {
            return
          }
          if (event.type === 'pointercancel') {
            moving = undefined
            soon()
            return
          }
          // Shown until the page's own answer comes.
          current = { ...current, edit: made }
          moving = undefined
          Queue.offerUnsafe(queue, made)
          soon()
        }

        picture.addEventListener('load', soon)
        picture.src = first.url
        canvas.addEventListener('pointerdown', down)
        canvas.addEventListener('pointermove', move)
        canvas.addEventListener('pointerup', up)
        canvas.addEventListener('pointercancel', up)
        const sized = new ResizeObserver(soon)
        if (canvas.parentElement !== null) {
          sized.observe(canvas.parentElement)
        }
        yield* Effect.addFinalizer(() =>
          Effect.sync(() => {
            sized.disconnect()
            cancelAnimationFrame(frame)
            picture.removeEventListener('load', soon)
            canvas.removeEventListener('pointerdown', down)
            canvas.removeEventListener('pointermove', move)
            canvas.removeEventListener('pointerup', up)
            canvas.removeEventListener('pointercancel', up)
          }),
        )
        yield* Stream.runForEach(changes, args =>
          Effect.sync(() => {
            current = args
            press = undefined
            moving = undefined
            soon()
          }),
        )
      }),
    ),
)

/** What is cut away darkened, and the crop's frame with its corners. */
const drawCrop = (
  pen: CanvasRenderingContext2D,
  crop: Crop,
  width: number,
  height: number,
  dense: number,
) => {
  const x = crop.x * width
  const y = crop.y * height
  const w = crop.width * width
  const h = crop.height * height
  pen.save()
  pen.fillStyle = 'rgba(0, 0, 0, 0.55)'
  pen.beginPath()
  pen.rect(0, 0, width, height)
  pen.rect(x, y, w, h)
  pen.fill('evenodd')
  pen.strokeStyle = 'rgba(255, 255, 255, 0.5)'
  pen.lineWidth = dense
  pen.beginPath()
  for (const third of [1 / 3, 2 / 3]) {
    pen.moveTo(x + w * third, y)
    pen.lineTo(x + w * third, y + h)
    pen.moveTo(x, y + h * third)
    pen.lineTo(x + w, y + h * third)
  }
  pen.stroke()
  const thick = 3 * dense
  const long = Math.min(20 * dense, w / 3, h / 3)
  pen.strokeStyle = '#ffffff'
  pen.strokeRect(x, y, w, h)
  pen.lineWidth = thick
  pen.beginPath()
  for (const [cx, sx] of [
    [x + thick / 2, 1],
    [x + w - thick / 2, -1],
  ] as const) {
    for (const [cy, sy] of [
      [y + thick / 2, 1],
      [y + h - thick / 2, -1],
    ] as const) {
      pen.moveTo(cx + sx * long, cy)
      pen.lineTo(cx, cy)
      pen.lineTo(cx, cy + sy * long)
    }
  }
  pen.stroke()
  pen.restore()
}

/** Holds a video at a moment: the newest asked for, one seek at a time. */
export const ShowMoment = Mount.makeStream(
  'ShowMoment',
  { args: { at: Schema.Number } },
  (own: HTMLVideoElement, first, changes) =>
    Stream.callback<never>(
      Effect.fnUntraced(function* () {
        let video = own
        let wanted = first.at
        let shown = -1
        const go = () => {
          if (video.readyState > 0 && !video.seeking && shown !== wanted) {
            shown = wanted
            video.currentTime = wanted
          }
        }
        const listen = () => {
          video.addEventListener('loadedmetadata', go)
          video.addEventListener('seeked', go)
        }
        const unlisten = () => {
          video.removeEventListener('loadedmetadata', go)
          video.removeEventListener('seeked', go)
        }
        // Another took its place, as it did not open (mediaOpening.ts).
        const onStandIn = (event: Event) => {
          if (
            event instanceof CustomEvent &&
            event.detail instanceof HTMLVideoElement
          ) {
            unlisten()
            video = event.detail
            shown = -1
            listen()
            go()
          }
        }
        listen()
        own.addEventListener(STANDS_IN, onStandIn)
        yield* Effect.addFinalizer(() =>
          Effect.sync(() => {
            unlisten()
            own.removeEventListener(STANDS_IN, onStandIn)
          }),
        )
        yield* Stream.runForEach(changes, ({ at }) =>
          Effect.sync(() => {
            wanted = at
            go()
          }),
        )
      }),
    ),
)

// Updates

/** The shape's width over its height in fractions of the turned photo. */
export const ratioOf = (what: PictureEditor): number => {
  const ratio = SHAPES.find(({ name }) => name === what.shape)?.ratio
  if (ratio === undefined) {
    return 0
  }
  const { width, height } = shownSize(what.edit, what)
  return ratio === 'own' ? 1 : (ratio * height) / width
}

const change = ($: Step, f: (editor: MediaEditor) => MediaEditor): Step =>
  $.evolve({ mediaEditor: open => Option.map(open, f) })

const changePicture = (
  $: Step,
  f: (what: PictureEditor) => PictureEditor,
): Step =>
  change($, editor =>
    editor.what.kind === 'picture' && !editor.working
      ? { ...editor, error: '', what: f(editor.what) }
      : editor,
  )

const edited = (what: PictureEditor, edit: PictureEdit): PictureEditor => ({
  ...what,
  edit,
  past: [...what.past, what.edit],
})

// A part shorter than this is no video.
const SHORTEST = 0.5

/** The video's edit after one of its ends, or its cover, was moved. */
export const videoEdited = (
  what: VideoEditor,
  end: 'from' | 'to' | 'cover',
  value: number,
): VideoEditor => {
  const { edit, keys, duration } = what
  const within = (time: number, from: number, to: number) =>
    Math.min(to, Math.max(from, time))
  const from =
    end === 'from'
      ? nearestKey(keys, value, Math.max(edit.to - SHORTEST, 0) + 0.01)
      : edit.from
  const to =
    end === 'to'
      ? within(value, Math.min(from + SHORTEST, duration), duration)
      : edit.to
  const cover = within(end === 'cover' ? value : edit.cover, from, to)
  return {
    ...what,
    edit: { from, to, cover },
    at: end === 'from' ? from : end === 'to' ? to : cover,
  }
}

const close = ($: Step): Step =>
  Option.match($.model.mediaEditor, {
    onNone: () => $,
    onSome: ({ url }) =>
      $.evolve({ mediaEditor: Option.none() }).run(
        DropPictures.make({ urls: [url] }),
      ),
  })

const itemOf = (model: Model, key: number): SendItem | undefined =>
  Option.getOrUndefined(model.sendPreview)?.items.find(item => item.key === key)

export const mediaEditorUpdates = {
  ClickedEditItem: ($: Step, { key }: { readonly key: number }): Step => {
    const item = itemOf($.model, key)
    return item === undefined || Option.isSome($.model.mediaEditor)
      ? $
      : $.run(
          OpenMediaEditor.make({
            key,
            file: item.original ?? item.file,
            video: item.kind === 'video',
            ...(item.picture === undefined ? {} : { picture: item.picture }),
            ...(item.video === undefined ? {} : { trim: item.video }),
          }),
        )
  },
  OpenedMediaEditor: (
    $: Step,
    { editor }: { readonly editor: MediaEditor },
  ): Step =>
    // Taken out of the preview, or sent, or another is open meanwhile.
    itemOf($.model, editor.key) === undefined ||
    Option.isSome($.model.mediaEditor)
      ? $.run(DropPictures.make({ urls: [editor.url] }))
      : $.evolve({ mediaEditor: Option.some(editor) }),
  FailedMediaEditor: ($: Step, { error }: { readonly error: string }): Step =>
    Option.isSome($.model.mediaEditor)
      ? change($, editor => ({ ...editor, working: false, error }))
      : $.evolve({ notice: error }),
  ClosedMediaEditor: close,
  EditedPicture: ($: Step, { edit }: { readonly edit: PictureEdit }): Step =>
    changePicture($, what => edited(what, edit)),
  ClickedUndoEdit: ($: Step): Step =>
    changePicture($, what => {
      const last = what.past.at(-1)
      return last === undefined
        ? what
        : { ...what, edit: last, past: what.past.slice(0, -1), shape: 'Free' }
    }),
  ClickedTurnPicture: ($: Step): Step =>
    changePicture($, what => ({
      ...edited(what, turned(what.edit)),
      shape: 'Free',
    })),
  ClickedMirrorPicture: ($: Step): Step =>
    changePicture($, what => edited(what, mirrored(what.edit))),
  ClickedEditTool: ($: Step, { tool }: { readonly tool: Tool }): Step =>
    changePicture($, what => ({ ...what, tool })),
  ClickedCropShape: ($: Step, { name }: { readonly name: string }): Step =>
    changePicture($, what => {
      const next = { ...what, shape: name }
      const ratio = ratioOf(next)
      return ratio === 0
        ? next
        : edited(next, { ...what.edit, crop: shaped(WHOLE, ratio) })
    }),
  ClickedMarkColour: ($: Step, { colour }: { readonly colour: string }): Step =>
    changePicture($, what => ({ ...what, colour })),
  ChangedMarkThickness: (
    $: Step,
    { value }: { readonly value: number },
  ): Step => changePicture($, what => ({ ...what, thickness: value })),
  UpdatedMarkText: ($: Step, { value }: { readonly value: string }): Step =>
    changePicture($, what => ({ ...what, text: value })),
  // In the middle of what is seen; it is dragged from there.
  ClickedAddMarkText: ($: Step): Step =>
    changePicture($, what => {
      const { edit } = what
      const text = what.text.trim()
      return text === ''
        ? what
        : {
            ...edited(what, {
              ...edit,
              marks: [
                ...edit.marks,
                {
                  kind: 'text',
                  text,
                  at: toPicture(edit, {
                    x: edit.crop.x + edit.crop.width / 2,
                    y: edit.crop.y + edit.crop.height / 2,
                  }),
                  colour: what.colour,
                  size: what.thickness * LETTERS,
                  turns: edit.turns,
                  mirrored: edit.mirrored,
                },
              ],
            }),
            text: '',
          }
    }),
  ChangedVideoEdit: (
    $: Step,
    {
      end,
      value,
    }: { readonly end: 'from' | 'to' | 'cover'; readonly value: number },
  ): Step =>
    change($, editor =>
      editor.what.kind === 'video' && !editor.working
        ? { ...editor, error: '', what: videoEdited(editor.what, end, value) }
        : editor,
    ),
  ClickedDoneEditing: ($: Step): Step =>
    Option.match($.model.mediaEditor, {
      onNone: () => $,
      onSome: ({ key, file, what, working }) =>
        working
          ? $
          : change($, editor => ({ ...editor, working: true, error: '' })).run(
              MakeEditedMedia.make({
                key,
                file,
                ...(what.kind === 'picture'
                  ? { duration: 0, picture: what.edit }
                  : { duration: what.duration, video: what.edit }),
              }),
            ),
    }),
  MadeEditedMedia: (
    $: Step,
    {
      key,
      file,
      url,
      picture,
      video,
    }: {
      readonly key: number
      readonly file: File
      readonly url: string
      readonly picture?: PictureEdit | undefined
      readonly video?: VideoEdit | undefined
    },
  ): Step => {
    const item = itemOf($.model, key)
    const editor = Option.getOrUndefined($.model.mediaEditor)
    // Closed meanwhile: the edits are given up.
    if (item === undefined || editor?.key !== key || !editor.working) {
      return $.run(DropPictures.make({ urls: [url] }))
    }
    return close($)
      .evolve({
        sendPreview: open =>
          Option.map(open, preview => ({
            ...preview,
            items: preview.items.map(each =>
              each.key === key
                ? {
                    ...each,
                    file,
                    url,
                    original: editor.file,
                    ...(picture === undefined ? {} : { picture }),
                    ...(video === undefined ? {} : { video }),
                  }
                : each,
            ),
          })),
      })
      .run(DropPictures.make({ urls: [item.url] }))
  },
}

/** What Back closes: the editor, before the preview under it. */
export const mediaEditorBack = (model: Model): Option.Option<Message> =>
  Option.map(model.mediaEditor, () => Message.ClosedMediaEditor())

// View

const BUTTON =
  'flex h-9 min-w-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 px-3 text-[14px] font-medium text-white disabled:cursor-default disabled:opacity-40'
const QUIET = `${BUTTON} bg-transparent hover:bg-white/15`

const choice = (
  name: string,
  on: boolean,
  message: Message,
  h: Html.H<Message>,
) =>
  h.button
    .class(
      `${BUTTON} ${on ? 'bg-white/25' : 'bg-transparent hover:bg-white/15'}`,
    )
    .attrs({ type: 'button', 'aria-pressed': on ? 'true' : 'false' })
    .on('click', message)
    .children(name)

const slider = (
  name: string,
  value: number,
  range: {
    readonly min: number
    readonly max: number
    readonly step: number
    readonly says: string
  },
  message: (value: number) => Message,
  h: Html.H<Message>,
) =>
  h.input
    .class('min-w-0 flex-1 cursor-pointer accent-white')
    .attrs({
      type: 'range',
      min: String(range.min),
      max: String(range.max),
      step: String(range.step),
      'aria-label': name,
      'aria-valuetext': range.says,
    })
    .prop('value', String(value))
    .on('input', event => message(Number(event.value)))

const markTools = (what: PictureEditor, h: Html.H<Message>) => [
  h.div
    .class('flex flex-wrap items-center justify-center gap-2')
    .attrs({ role: 'group', 'aria-label': t('Colour') })
    .children(
      ...COLOURS.map(({ name, value }) =>
        h.button
          .key(name)
          .class(
            `size-7 cursor-pointer rounded-full border-2 p-0 ${what.colour === value ? 'scale-115 border-white' : 'border-white/35'}`,
          )
          .style({ background: value })
          .attrs({
            type: 'button',
            'aria-label': t(name),
            'aria-pressed': what.colour === value ? 'true' : 'false',
          })
          .on('click', Message.ClickedMarkColour({ colour: value })),
      ),
    ),
  h.label
    .class('flex w-full max-w-[24rem] items-center gap-3 text-[13px]')
    .children(
      t('Size'),
      slider(
        t('Size'),
        what.thickness,
        { min: 1, max: MOST_THICK, step: 1, says: String(what.thickness) },
        value => Message.ChangedMarkThickness({ value }),
        h,
      ),
    ),
]

const pictureTools = (what: PictureEditor, h: Html.H<Message>) => {
  const icon = (
    name: string,
    message: Message,
    drawn: ReturnType<typeof turnIcon<Message>>,
    disabled = false,
  ) =>
    h.button
      .class(QUIET)
      .attrs({ type: 'button', 'aria-label': name, title: name })
      .disabled(disabled)
      .on('click', message)
      .children(drawn)
  return [
    ...(what.tool === 'crop'
      ? [
          h.div
            .key('shapes')
            .class(`flex max-w-full gap-1 overflow-x-auto ${SIDE_SCROLL}`)
            .attrs({ role: 'group', 'aria-label': t('Shape') })
            .children(
              ...SHAPES.map(({ name }) =>
                choice(
                  t(name),
                  what.shape === name,
                  Message.ClickedCropShape({ name }),
                  h,
                ),
              ),
            ),
        ]
      : markTools(what, h)),
    ...(what.tool === 'text'
      ? [
          h.div
            .key('text')
            .class('flex w-full max-w-[24rem] gap-2')
            .children(
              h.textarea
                .class(
                  'h-10 min-w-0 flex-1 resize-none rounded-tg-field border-0 bg-white/15 px-3 py-2 text-[16px] text-white outline-none placeholder:text-white/60',
                )
                .attrs({
                  rows: '1',
                  placeholder: t('Text'),
                  'aria-label': t('Text on the photo'),
                })
                .value(what.text)
                .on('input', ({ value }) => Message.UpdatedMarkText({ value })),
              h.button
                .class(`${BUTTON} bg-white/25`)
                .attrs({ type: 'button' })
                .disabled(what.text.trim() === '')
                .on('click', Message.ClickedAddMarkText())
                .children(t('Add')),
            ),
        ]
      : []),
    h.div
      .key('tools')
      .class('flex items-center gap-1')
      .children(
        choice(
          t('Crop'),
          what.tool === 'crop',
          Message.ClickedEditTool({ tool: 'crop' }),
          h,
        ),
        choice(
          t('Draw'),
          what.tool === 'draw',
          Message.ClickedEditTool({ tool: 'draw' }),
          h,
        ),
        choice(
          t('Text'),
          what.tool === 'text',
          Message.ClickedEditTool({ tool: 'text' }),
          h,
        ),
        icon(t('Turn'), Message.ClickedTurnPicture(), turnIcon(h)),
        icon(t('Mirror'), Message.ClickedMirrorPicture(), mirrorIcon(h)),
        icon(
          t('Undo'),
          Message.ClickedUndoEdit(),
          undoIcon(h),
          what.past.length === 0,
        ),
      ),
  ]
}

/** 63.4 is "1:03.4". */
export const momentLabel = (seconds: number): string => {
  const tenths = Math.round(seconds * 10)
  const minutes = Math.floor(tenths / 600)
  const rest = ((tenths % 600) / 10).toFixed(1).padStart(4, '0')
  return `${minutes}:${rest}`
}

const videoTools = (what: VideoEditor, h: Html.H<Message>) => {
  const row = (name: string, end: 'from' | 'to' | 'cover') =>
    h.label
      .key(end)
      .class('flex w-full max-w-[28rem] items-center gap-3 text-[13px]')
      .children(
        h.span.class('w-10').children(name),
        slider(
          name,
          what.edit[end],
          {
            min: 0,
            max: what.duration,
            step: 0.01,
            says: momentLabel(what.edit[end]),
          },
          value => Message.ChangedVideoEdit({ end, value }),
          h,
        ),
        h.span
          .class('w-14 text-right tabular-nums')
          .children(momentLabel(what.edit[end])),
      )
  return [
    ...(what.keys.length === 0
      ? [
          h.p
            .key('whole')
            .class('m-0 text-center text-[13px] text-white/70')
            .children(t('This video cannot be trimmed here.')),
        ]
      : [
          row(t('Start##of a video'), 'from'),
          row(t('End'), 'to'),
          h.p
            .key('length')
            .class('m-0 text-[13px] text-white/70')
            .children(
              t('Length {moment}', {
                moment: momentLabel(what.edit.to - what.edit.from),
              }),
            ),
        ]),
    row(t('Cover'), 'cover'),
  ]
}

/** The editor over the preview. */
export const mediaEditorDialog = (model: Model, h: Html.H<Message>) => {
  const editor = Option.getOrUndefined(model.mediaEditor)
  if (editor === undefined) {
    return null
  }
  const { what, url, working, error } = editor
  const heading = what.kind === 'picture' ? t('Edit photo') : t('Edit video')
  return h.div
    .class(
      'tg-media-editor fixed inset-0 z-110 flex flex-col bg-black pt-[env(safe-area-inset-top)] pb-[env(safe-area-inset-bottom)] text-white',
    )
    .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': heading })
    .children(
      h.div.class('flex shrink-0 items-center justify-between p-2').children(
        h.button
          .class(QUIET)
          .attrs({ type: 'button' })
          .on('click', Message.ClosedMediaEditor())
          .children(t('Cancel')),
        h.h2.class('m-0 text-[16px] font-semibold').children(heading),
        h.button
          .class(QUIET)
          .attrs({ type: 'button' })
          .disabled(working)
          .on('click', Message.ClickedDoneEditing())
          .children(working ? t('Working…') : t('Done')),
      ),
      h.div
        .class(
          'relative mx-3 flex min-h-0 flex-1 items-center justify-center overflow-hidden',
        )
        .children(
          what.kind === 'picture'
            ? h.canvas
                .key('picture')
                .class('block touch-none')
                .attrs({ 'aria-label': t('The photo as it will be sent') })
                .onMount(
                  Mount.map(
                    EditPicture({
                      url,
                      width: what.width,
                      height: what.height,
                      edit: what.edit,
                      tool: what.tool,
                      ratio: ratioOf(what),
                      colour: what.colour,
                      thickness: what.thickness,
                    }),
                    edit => Message.EditedPicture({ edit }),
                  ),
                )
            : h.video
                .key('video')
                .class('max-h-full max-w-full')
                .attrs({
                  src: url,
                  preload: 'auto',
                  playsinline: '',
                  'aria-label': editor.file.name,
                })
                .prop('muted', silent().muted)
                .prop('volume', silent().volume)
                .onMount(ShowMoment({ at: what.at })),
        ),
      h.div
        .class('flex shrink-0 flex-col items-center gap-3 p-3')
        .children(
          error === ''
            ? null
            : h.p
                .class('m-0 text-center text-[14px] text-[#ff8a80]')
                .attrs({ role: 'alert' })
                .children(error),
          ...(what.kind === 'picture'
            ? pictureTools(what, h)
            : videoTools(what, h)),
        ),
    )
}
