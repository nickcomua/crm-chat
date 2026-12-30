/** What is known of who ever wrote in the private chats (shownChat.ts). */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'

/** As `Talk` in crates/core/src/shown.rs. */
export const Talk = Schema.Literals([
  'unknown',
  'service',
  'unanswered',
  'answered',
])
export type Talk = typeof Talk.Type

/** What was found out of a chat when its newest message was of `date`. */
export const Found = Schema.Struct({
  talk: Talk,
  // How many of its newest messages are without a word.
  wordless: Schema.optional(Schema.Number),
  date: Schema.Number,
})
export type Found = typeof Found.Type
export const Talks = Schema.Record(Schema.String, Found)
export type Talks = typeof Talks.Type

export const ShownChats = Schema.Struct({
  // The shell heard what the person chose, and said what it knew.
  told: Schema.Boolean,
  // By chat id.
  talks: Talks,
  // Asked about this run, and of which date the newest message was then.
  asked: Schema.Record(Schema.String, Schema.Number),
  // When this run began to ask, in Unix seconds.
  since: Schema.Number,
  // The network whose "Not answered yet" stands in place of its chats.
  open: Schema.String,
  // The contacts' chats, until the contacts are read: from the last visit.
  contacts: Schema.Array(Schema.String),
})
export type ShownChats = typeof ShownChats.Type

export const noShownChats: ShownChats = {
  told: false,
  talks: {},
  asked: {},
  since: 0,
  open: '',
  contacts: [],
}

const KEPT_KEY = 'crm-chat.shown-chats'

/** What this page's next start needs, so that no chat shows for a moment
 *  that is out of the list, nor a contact's goes from it. */
const Kept = Schema.Struct({
  talks: Talks,
  contacts: Schema.Array(Schema.String),
})
export type Kept = typeof Kept.Type
const decodeKept = Schema.decodeUnknownOption(Schema.fromJsonString(Kept))

/** As the last visit left it. */
export const restoredShownChats = (): ShownChats => {
  try {
    return Option.match(decodeKept(localStorage.getItem(KEPT_KEY) ?? ''), {
      onNone: () => noShownChats,
      onSome: kept => ({ ...noShownChats, ...kept }),
    })
  } catch {
    return noShownChats
  }
}

/** Keeps `Kept` as JSON. */
export const keepShownChats = (kept: string): Effect.Effect<void> =>
  Effect.sync(() => {
    try {
      localStorage.setItem(KEPT_KEY, kept)
    } catch {
      // Storage is blocked or full: the shell says it again.
    }
  })

/** What happens here. A type of its own: TypeScript refuses unions of more
 *  than a thousand kinds, which the app's `Message` is close to. */
export const ShownMessage = UiSchema.TaggedEnum({
  // The shell has the rules, and answered what it knew; or could not.
  ToldShown: { talks: Talks, at: Schema.Number },
  // What was said in a chat; without `found` it could not be asked.
  FoundTalk: {
    chatId: Schema.String,
    date: Schema.Number,
    found: Schema.optional(Found),
  },
  // "Not answered yet" of a network opens, and closes ('').
  ClickedNotAnswered: { network: Schema.String },
  // "Show in chats" there.
  ClickedShowInChats: { chatId: Schema.String },
  // Settings.
  ToggledHideService: {},
  ToggledQuietShares: {},
  ToggledStrangersApart: { network: Schema.String },
})
export type ShownMessage = typeof ShownMessage.Type

export const shownChatMessages = {
  GotShownMessage: { message: ShownMessage },
}
