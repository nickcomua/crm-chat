/**
 * The files about to be sent, with a caption, as Telegram's apps ask before
 * they send: photos and videos as pictures, music and other files by name.
 * The attach menu's file inputs, the camera and the music library all come
 * here (`ChoseAttachment`). Schemas and pure rules only, so `message.ts` can
 * import it; the view, Commands and updates are in `sendPreviewView.ts`.
 */
import * as Schema from 'effect/Schema'

import { VideoEdit } from './mediaEditor'
import { PictureEdit } from './pictureEdit'
import { SendHow } from './sendHow'

/** One picked file. `url`: an object URL of a photo, a video or a song's
 *  cover, else ''. `song`: what a music file's tags say. `original`: the file as
 *  it was picked, once `file` was made from it in the editor (mediaEditor.ts);
 *  `picture`, `video`: what was done there. */
export const SendItem = Schema.Struct({
  key: Schema.Number,
  file: Schema.instanceOf(File),
  kind: Schema.Literals(['picture', 'video', 'music', 'file']),
  url: Schema.String,
  song: Schema.optional(
    Schema.Struct({ title: Schema.String, artist: Schema.String }),
  ),
  original: Schema.optional(Schema.instanceOf(File)),
  picture: Schema.optional(PictureEdit),
  video: Schema.optional(VideoEdit),
})
export type SendItem = typeof SendItem.Type

/** Whether the preview offers to edit it: a GIF would stop moving. */
export const canEdit = (item: SendItem): boolean =>
  item.kind === 'video' ||
  (item.kind === 'picture' && item.file.type !== 'image/gif')

/** What is about to be sent, and to which chat. */
export const SendPreviewState = Schema.Option(
  Schema.Struct({
    chatId: Schema.String,
    items: Schema.Array(SendItem),
    caption: Schema.String,
    how: SendHow,
  }),
)

/** The page's messages for the preview (merged into `message.ts`). */
export const sendPreviewMessages = {
  // The picked files' pictures are ready to show.
  OpenedSendPreview: { chatId: Schema.String, items: Schema.Array(SendItem) },
  UpdatedSendCaption: { value: Schema.String },
  ChoseSendHow: { how: SendHow },
  ClickedRemoveSendItem: { key: Schema.Number },
  ClosedSendPreview: {},
  ClickedSendFiles: {},
} as const

// Telegram's albums, and Discord's posts, hold at most ten.
export const ALBUM_MAX = 10

/** How picked files go out: together as albums, or one by one. */
export type Batch<A> = {
  readonly album: boolean
  readonly files: ReadonlyArray<A>
}

/**
 * Splits picked files into what is sent, in the order they were picked: runs
 * of photos and videos as albums of up to ten where the network has albums,
 * everything else one at a time.
 */
export const batchesOf = <A>(
  files: ReadonlyArray<A>,
  options: {
    readonly albums: boolean
    readonly visual: (file: A) => boolean
  },
): ReadonlyArray<Batch<A>> => {
  const batches: Array<{ album: boolean; files: Array<A> }> = []
  for (const file of files) {
    const last = batches.at(-1)
    const joins = options.albums && options.visual(file)
    if (
      last !== undefined &&
      joins &&
      last.album &&
      last.files.length < ALBUM_MAX
    ) {
      last.files.push(file)
    } else {
      batches.push({ album: joins, files: [file] })
    }
  }
  // One photo alone is no album.
  return batches.map(batch => ({
    ...batch,
    album: batch.album && batch.files.length > 1,
  }))
}
