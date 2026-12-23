/**
 * What the page keeps of the GIF panel (`gifs.ts`), and its messages.
 * Schemas only, for `main.ts` and `message.ts`.
 */
import * as Schema from 'effect/Schema'

/** As `GifItem` in crates/core. */
export const GifItem = Schema.Struct({
  id: Schema.String,
  fileId: Schema.Number,
  thumbFileId: Schema.optional(Schema.Number),
  mini: Schema.optional(Schema.String),
  mime: Schema.String,
  width: Schema.Number,
  height: Schema.Number,
  duration: Schema.optional(Schema.Number),
  size: Schema.optional(Schema.Number),
})
export type GifItem = typeof GifItem.Type

export const GifPage = Schema.Struct({
  gifs: Schema.Array(GifItem),
  next: Schema.optional(Schema.String),
})

export const GifPanel = Schema.Struct({
  // Whose they are; '' before the panel opened.
  accountId: Schema.String,
  status: Schema.Literals(['Loading', 'Loaded', 'Failed']),
  saved: Schema.Array(GifItem),
  query: Schema.String,
  found: Schema.Array(GifItem),
  next: Schema.optional(Schema.String),
  search: Schema.Literals(['Idle', 'Loading', 'Failed']),
  // The one under the pointer moves; the others are stills.
  playing: Schema.String,
})
export type GifPanel = typeof GifPanel.Type

const of = { accountId: Schema.String }

export const gifMessages = {
  LoadedGifs: { ...of, gifs: Schema.Array(GifItem) },
  FailedGifs: of,
  UpdatedGifQuery: { value: Schema.String },
  // The person stopped typing a while ago: this is what they typed.
  PausedGifQuery: { query: Schema.String },
  ClickedMoreGifs: {},
  FoundGifs: { ...of, query: Schema.String, page: GifPage },
  FailedGifSearch: { ...of, query: Schema.String },
  PointedGif: { id: Schema.String },
  ClickedGif: { gif: GifItem },
  // From a message's menu, and from the panel.
  ClickedSaveGif: { chatId: Schema.String, messageId: Schema.String },
  ClickedUnsaveGif: { gif: GifItem },
  ChangedGifs: { ...of, notice: Schema.String },
}
