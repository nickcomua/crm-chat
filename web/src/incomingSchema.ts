/** Files another app hands to this one, as the page gets them (incoming.ts). */
import * as Schema from 'effect/Schema'

/** What the other app says of a file; many do not know its size. */
export const IncomingFile = Schema.Struct({
  name: Schema.String,
  mime: Schema.String,
  size: Schema.optional(Schema.Number),
})
export type IncomingFile = typeof IncomingFile.Type

export const Incoming = Schema.Struct({
  /** The Android app's name for all of them together. */
  id: Schema.String,
  about: Schema.Array(IncomingFile),
  /** Each as far as it is. */
  files: Schema.Array(
    Schema.Union([
      Schema.Literals(['Waiting', 'Failed']),
      Schema.instanceOf(File),
    ]),
  ),
  /** What has come of the one being read. */
  part: Schema.instanceOf(Blob),
  /** Milliseconds since anything came of it. */
  quiet: Schema.Number,
})
export type Incoming = typeof Incoming.Type

export const incomingMessages = {
  GotIncoming: {
    id: Schema.String,
    index: Schema.Number,
    state: Schema.Literals(['Coming', 'Done', 'Failed']),
    part: Schema.instanceOf(Blob),
    quiet: Schema.Number,
  },
}
