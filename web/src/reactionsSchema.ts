/**
 * What the page keeps of a message's reactions seen in full, and of the
 * double tap's one (`reactions.ts`), and their messages. Schemas only, for
 * `main.ts` and `message.ts`.
 */
import * as Schema from 'effect/Schema'

/** As `Reactor` in crates/core. */
export const Reactor = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  photo: Schema.optional(Schema.Number),
  emoji: Schema.String,
  custom: Schema.optional(Schema.String),
  date: Schema.Number,
})
export type Reactor = typeof Reactor.Type

export const ReactorPage = Schema.Struct({
  total: Schema.Number,
  people: Schema.Array(Reactor),
  next: Schema.optional(Schema.String),
})

/** The list of who reacted to a message, open over the chat. */
export const ReactorList = Schema.Struct({
  chatId: Schema.String,
  messageId: Schema.String,
  // Only that emoji's; "" for all.
  emoji: Schema.String,
  people: Schema.Array(Reactor),
  next: Schema.optional(Schema.String),
  status: Schema.Literals(['Loading', 'Loaded', 'Failed']),
  error: Schema.String,
})
export type ReactorList = typeof ReactorList.Type

const place = {
  chatId: Schema.String,
  messageId: Schema.String,
}

export const reactionMessages = {
  // The arrow after the menu's first reactions.
  ToggledEveryReaction: {},
  // The menu's "Reactions", a right click or a long press on a chip, or a
  // tab of the open list.
  OpenedReactors: { ...place, emoji: Schema.String },
  LoadedReactors: { ...place, emoji: Schema.String, page: ReactorPage },
  FailedReactors: {
    ...place,
    emoji: Schema.String,
    error: Schema.String,
  },
  ClickedMoreReactors: {},
  ClosedReactors: {},
  // A double tap on a message.
  DoubleTapped: place,
  // The account's quick reaction, and the message that waits for it.
  LoadedQuickReaction: {
    accountId: Schema.String,
    emoji: Schema.String,
    on: Schema.optional(Schema.Struct(place)),
  },
  ChoseQuickReaction: { emoji: Schema.String },
  FailedQuickReaction: {
    accountId: Schema.String,
    before: Schema.String,
    error: Schema.String,
  },
}
