/**
 * What the page keeps of the video open in the viewer (`videoSizes.ts`),
 * and its messages. Schemas only, for `main.ts` and `message.ts`.
 */
import * as Schema from 'effect/Schema'

/** As `VideoQuality` in crates/core. */
export const VideoSize = Schema.Struct({
  fileId: Schema.Number,
  width: Schema.Number,
  height: Schema.Number,
  size: Schema.Number,
  mime: Schema.String,
})
export type VideoSize = typeof VideoSize.Type

export const VideoSizes = Schema.Struct({
  messageId: Schema.String,
  sizes: Schema.Array(VideoSize),
  // The one picked, and where the video was then, in seconds. None picked:
  // the message's own file.
  chosen: Schema.optional(Schema.Number),
  from: Schema.optional(Schema.Number),
})
export type VideoSizes = typeof VideoSizes.Type

export const videoSizeMessages = {
  LoadedVideoSizes: {
    messageId: Schema.String,
    sizes: Schema.Array(VideoSize),
  },
  ChoseVideoSize: { fileId: Schema.Number },
  FoundVideoPlace: {
    messageId: Schema.String,
    fileId: Schema.Number,
    from: Schema.Number,
  },
}
