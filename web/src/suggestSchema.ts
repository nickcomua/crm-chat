/**
 * What the page keeps of the suggestions while a message is written
 * (`suggest.ts`), and their messages. Schemas only, for `main.ts` and
 * `message.ts`.
 */
import * as Schema from 'effect/Schema'

import { QuickReply } from './roomsSchema'
import { StickerItem } from './telegram'

/** The message field's caret, or what is chosen in it. */
export const Caret = Schema.Struct({
  start: Schema.Number,
  end: Schema.Number,
})
export type Caret = typeof Caret.Type

/** As `Mentionable` in crates/core. */
export const Mentionable = Schema.Struct({
  user: Schema.String,
  name: Schema.String,
  username: Schema.optional(Schema.String),
  photo: Schema.optional(Schema.Number),
  insert: Schema.String,
})
export type Mentionable = typeof Mentionable.Type

/** What the caret stands in: the kind, and what is typed of it. */
export const SuggestFor = Schema.Struct({
  kind: Schema.Literals(['people', 'hashtags', 'emoji', 'stickers', 'replies']),
  query: Schema.String,
  // Where it starts in the text, with its "@", "#", ":" or "/".
  from: Schema.Number,
  to: Schema.Number,
})
export type SuggestFor = typeof SuggestFor.Type

export const Suggestions = Schema.Struct({
  for: SuggestFor,
  people: Schema.Array(Mentionable),
  hashtags: Schema.Array(Schema.String),
  emoji: Schema.Array(Schema.String),
  stickers: Schema.Array(StickerItem),
  replies: Schema.Array(QuickReply),
  // The one Enter takes.
  at: Schema.Number,
})
export type Suggestions = typeof Suggestions.Type

export const suggestMessages = {
  // The caret moved, or something was chosen, in the message field.
  MovedCaret: { start: Schema.Number, end: Schema.Number },
  // Keys while suggestions show: the field gives them away.
  PressedInSuggestions: {
    key: Schema.Literals(['up', 'down', 'take', 'close']),
  },
  FoundPeopleToName: {
    chatId: Schema.String,
    query: Schema.String,
    people: Schema.Array(Mentionable),
  },
  FoundHashtags: {
    query: Schema.String,
    hashtags: Schema.Array(Schema.String),
  },
  FoundEmojiStickers: {
    query: Schema.String,
    stickers: Schema.Array(StickerItem),
  },
  FoundQuickReplies: {
    query: Schema.String,
    replies: Schema.Array(QuickReply),
  },
  ClickedSuggestion: { index: Schema.Number },
}
