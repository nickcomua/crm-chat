/** What `outgoing.ts` keeps in the Model, and what its Commands take.
 *  Schemas only, so main.ts and message.ts can import it. */
import * as Schema from 'effect/Schema'

import { ChatLine, MediaKind } from './chatFace'
import { SendOptions } from './sendOptions'

/** What sending one file takes. */
export const mediaArgs = {
  accountId: Schema.String,
  chatId: Schema.String,
  kind: MediaKind,
  file: Schema.instanceOf(File),
  caption: Schema.String,
  replyTo: Schema.optional(Schema.String),
  options: Schema.optional(SendOptions),
  // A recording's length and waveform, known without reading the file;
  // a round video's side and still.
  duration: Schema.optional(Schema.Number),
  waveform: Schema.optional(Schema.Array(Schema.Number)),
  side: Schema.optional(Schema.Number),
  still: Schema.optional(Schema.instanceOf(Blob)),
  // Covered until a tap, and the seconds it lasts once opened (sendHow.ts).
  covered: Schema.optional(Schema.Boolean),
  timer: Schema.optional(Schema.Number),
  // Files picked together go out in their order (upload.ts).
  batch: Schema.optional(Schema.String),
}

/** What sending an album takes. */
export const albumArgs = {
  accountId: Schema.String,
  chatId: Schema.String,
  files: Schema.Array(Schema.instanceOf(File)),
  caption: Schema.String,
  replyTo: Schema.optional(Schema.String),
  options: Schema.optional(SendOptions),
  covered: Schema.optional(Schema.Boolean),
  batch: Schema.optional(Schema.String),
}

/** The page's own message a send is for, which its answer names. */
export const outgoingKey = Schema.optional(Schema.String)

/** Set when nothing else of this account was on its way to the chat. */
export const outgoingAlone = Schema.optional(Schema.Boolean)

/** One send on its way, or failed. */
export const Outgoing = Schema.Struct({
  key: Schema.String,
  accountId: Schema.String,
  chatId: Schema.String,
  send: Schema.Union([
    Schema.TaggedStruct('Media', { args: Schema.Struct(mediaArgs) }),
    Schema.TaggedStruct('Album', { args: Schema.Struct(albumArgs) }),
    // The app closed meanwhile (outgoingKept.ts): its files are gone.
    // `alone`: nothing else was on its way there; `at`: when this page started.
    Schema.TaggedStruct('Gone', { alone: Schema.Boolean, at: Schema.Number }),
  ]),
  // The messages it shows as, an album's one a file.
  lines: Schema.Array(ChatLine),
  // Those the network's own message already stands for: its id, by theirs.
  arrived: Schema.Record(Schema.String, Schema.String),
})
export type Outgoing = typeof Outgoing.Type
