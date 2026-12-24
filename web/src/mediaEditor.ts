/**
 * The media editor: a photo is turned, cropped, drawn and written on, a video
 * shortened and given its cover, before it is sent, on every network. The
 * picked file is never changed: the preview (sendPreview.ts) keeps it beside
 * the file made from it, so what was done can be changed again. Schemas only,
 * so `message.ts` can import them; the view, Commands and updates are in
 * `mediaEditorView.ts`.
 */
import * as Schema from 'effect/Schema'

import { PictureEdit } from './pictureEdit'
import { english } from './words'

/** What is kept of a video, in seconds of the picked one. */
export const VideoEdit = Schema.Struct({
  from: Schema.Number,
  to: Schema.Number,
  /** The moment shown before it is played. */
  cover: Schema.Number,
})
export type VideoEdit = typeof VideoEdit.Type

export const Tool = Schema.Literals(['crop', 'draw', 'text'])
export type Tool = typeof Tool.Type

/** The crop's shape; its sides swap when the photo is turned. */
export const SHAPES = [
  { name: english('Free'), ratio: undefined },
  { name: english('Original'), ratio: 'own' },
  { name: english('Square'), ratio: 1 },
  { name: '4:3', ratio: 4 / 3 },
  { name: '3:4', ratio: 3 / 4 },
  { name: '16:9', ratio: 16 / 9 },
  { name: '9:16', ratio: 9 / 16 },
] as const

export const COLOURS = [
  { name: english('White'), value: '#ffffff' },
  { name: english('Black'), value: '#000000' },
  { name: english('Red'), value: '#ff3b30' },
  { name: english('Orange'), value: '#ff9500' },
  { name: english('Yellow'), value: '#ffcc00' },
  { name: english('Green'), value: '#34c759' },
  { name: english('Blue'), value: '#0a84ff' },
  { name: english('Purple'), value: '#af52de' },
] as const

const PictureEditor = Schema.Struct({
  kind: Schema.Literal('picture'),
  width: Schema.Number,
  height: Schema.Number,
  edit: PictureEdit,
  // What it was before each change, the newest last.
  past: Schema.Array(PictureEdit),
  tool: Tool,
  shape: Schema.String,
  colour: Schema.String,
  // How thick a line is, 1 to 10; a text is as many times larger.
  thickness: Schema.Number,
  text: Schema.String,
})

const VideoEditor = Schema.Struct({
  kind: Schema.Literal('video'),
  duration: Schema.Number,
  // Where it can begin (mp4Trim.ts); none for one that cannot be shortened.
  keys: Schema.Array(Schema.Number),
  edit: VideoEdit,
  // The moment the picture shows.
  at: Schema.Number,
})

export const MediaEditor = Schema.Struct({
  /** The preview's item. */
  key: Schema.Number,
  /** As it was picked. */
  file: Schema.instanceOf(File),
  url: Schema.String,
  what: Schema.Union([PictureEditor, VideoEditor]),
  // The new file is being made.
  working: Schema.Boolean,
  error: Schema.String,
})
export type MediaEditor = typeof MediaEditor.Type

export const MediaEditorState = Schema.Option(MediaEditor)

/** The page's messages for the editor (merged into `message.ts`). */
export const mediaEditorMessages = {
  ClickedEditItem: { key: Schema.Number },
  OpenedMediaEditor: { editor: MediaEditor },
  FailedMediaEditor: { error: Schema.String },
  ClosedMediaEditor: {},
  // The photo, with what was done on it at once.
  EditedPicture: { edit: PictureEdit },
  ClickedUndoEdit: {},
  ClickedTurnPicture: {},
  ClickedMirrorPicture: {},
  ClickedEditTool: { tool: Tool },
  ClickedCropShape: { name: Schema.String },
  ClickedMarkColour: { colour: Schema.String },
  ChangedMarkThickness: { value: Schema.Number },
  UpdatedMarkText: { value: Schema.String },
  ClickedAddMarkText: {},
  ChangedVideoEdit: {
    end: Schema.Literals(['from', 'to', 'cover']),
    value: Schema.Number,
  },
  ClickedDoneEditing: {},
  MadeEditedMedia: {
    key: Schema.Number,
    file: Schema.instanceOf(File),
    url: Schema.String,
    picture: Schema.optional(PictureEdit),
    video: Schema.optional(VideoEdit),
  },
} as const
