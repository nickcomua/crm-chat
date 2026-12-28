/**
 * What the page knows of files sent as plain files that may play
 * (playable.ts): what their first bytes said, and the one being looked at.
 * State and messages; the handlers are in `playFiles.ts`.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

const Target = { chatId: Schema.String, messageId: Schema.String }

/** What a file plays as; `kind` '' for one that does not. */
export const Seen = Schema.Struct({
  kind: Schema.Literals(['video', 'audio', 'animation', '']),
  mime: Schema.String,
})
export type Seen = typeof Seen.Type

export const PlayFilesState = Schema.Struct({
  // By file key (`fileKey`).
  seen: Schema.Record(Schema.String, Seen),
  // The files being looked at, by file key.
  looking: Schema.Array(Schema.String),
  // Sounds the player could not play, by file key.
  mute: Schema.Array(Schema.String),
  // The one file the app is making playable (`makePlayable`), and how far
  // it is, in percent.
  making: Schema.Option(
    Schema.Struct({
      accountId: Schema.String,
      fileId: Schema.Number,
      key: Schema.String,
      percent: Schema.Number,
    }),
  ),
  // Those it was asked to make, by file key: each once.
  asked: Schema.Array(Schema.String),
})
export type PlayFilesState = typeof PlayFilesState.Type

export const initialPlayFiles: PlayFilesState = {
  seen: {},
  looking: [],
  mute: [],
  making: Option.none(),
  asked: [],
}

const File = { fileId: Schema.Number, mime: Schema.String }

export const playFilesMessages = {
  // A press on a file whose type and name do not say what it is.
  ClickedUnknownFile: { ...Target, ...File },
  LookedAtFile: { ...Target, ...File, key: Schema.String, seen: Seen },
  // The player could not play a file, or play on.
  FailedToPlay: File,
  // Another app of the device's is to play it.
  ClickedOpenElsewhere: { ...File, name: Schema.String },
  // The network gives a file by pieces no more: it comes whole.
  LostPieces: { ...File, key: Schema.String },
  // The file is there, and this player has no way to play it.
  FoundUnplayable: { fileId: Schema.Number, key: Schema.String },
  // The app is making it playable, has, or cannot (`url` '').
  ReportedMaking: { key: Schema.String, percent: Schema.Number },
  MadePlayable: {
    fileId: Schema.Number,
    key: Schema.String,
    url: Schema.String,
  },
} as const
