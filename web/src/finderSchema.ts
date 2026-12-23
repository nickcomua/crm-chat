/**
 * Looking for messages by words, kind and date, in one chat, in all of
 * them, or among public posts (docs/plans/telegram-gaps.md, 34). Schemas
 * only, so `message.ts` can import it; `finder.ts` does the rest.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { ChatLine, StoredFace } from './chatFace'

/** Kinds of messages (crates/core `SharedKind`); '' for any. */
export const FinderKind = Schema.Literals([
  '',
  'media',
  'files',
  'links',
  'music',
  'voice',
  'gifs',
])
export type FinderKind = typeof FinderKind.Type

export const FinderScope = Schema.Literals(['chat', 'all', 'public'])
export type FinderScope = typeof FinderScope.Type

export const FinderAsk = Schema.Struct({
  accountId: Schema.String,
  // The chat it was opened in; '' from the chat list.
  chatId: Schema.String,
  scope: FinderScope,
  text: Schema.String,
  kind: FinderKind,
  // Days, as a date input has them; '' for no bound.
  after: Schema.String,
  before: Schema.String,
})
export type FinderAsk = typeof FinderAsk.Type

export const Found = Schema.Struct({ chatId: Schema.String, line: ChatLine })

export const Finder = Schema.Struct({
  ask: FinderAsk,
  status: Schema.Literals(['Idle', 'Loading', 'Done']),
  // The search these results are of.
  asked: Schema.Option(FinderAsk),
  results: Schema.Array(Found),
  // Chats of the results that are not in the list.
  faces: Schema.Array(StoredFace),
  next: Schema.optional(Schema.String),
  // Why there is nothing (more), or the failure.
  note: Schema.String,
})
export type Finder = typeof Finder.Type

export const newFinder = (ask: FinderAsk): Finder => ({
  ask,
  status: 'Idle',
  asked: Option.none(),
  results: [],
  faces: [],
  note: '',
})

export const finderMessages = {
  // `chatId` "" for every chat of `accountId`.
  ClickedFinder: {
    chatId: Schema.String,
    accountId: Schema.optional(Schema.String),
  },
  // A #hashtag, $cashtag or /command in a message.
  ClickedTag: { tag: Schema.String },
  ChangedFinder: { ask: FinderAsk },
  SubmittedFinder: {},
  LoadedFinder: {
    ask: FinderAsk,
    from: Schema.optional(Schema.String),
    results: Schema.Array(Found),
    faces: Schema.Array(StoredFace),
    next: Schema.optional(Schema.String),
    note: Schema.String,
  },
  ClickedMoreFinder: {},
  ClickedFinderResult: { chatId: Schema.String, messageId: Schema.String },
  ClosedFinder: {},
  // The calendar: a day to go to in the open chat.
  ChoseDay: { chatId: Schema.String, value: Schema.String },
  FoundDay: {
    chatId: Schema.String,
    messageId: Schema.optional(Schema.String),
    error: Schema.optional(Schema.String),
  },
}
