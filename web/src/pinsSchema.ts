/**
 * A chat's pinned messages, all of them (docs/plans/telegram-gaps.md, 35).
 * Schemas only, so `message.ts` can import it; `pins.ts` does the rest.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { ChatLine } from './chatFace'

const Target = { chatId: Schema.String, messageId: Schema.String }

export const PinsState = Schema.Struct({
  // The chat whose pins these are, newest first.
  chatId: Schema.String,
  lines: Schema.Array(ChatLine),
  next: Schema.optional(Schema.String),
  // Which the bar shows: a tap goes there, and the one before it is next.
  at: Schema.Number,
  // The list is open.
  open: Schema.Boolean,
  loading: Schema.Boolean,
  // Asked: "Unpin all messages?"
  unpinning: Schema.Boolean,
  // A message about to be pinned, and whether members are told.
  asking: Schema.Option(Schema.Struct({ ...Target, notice: Schema.Boolean })),
})
export type PinsState = typeof PinsState.Type

export const initialPins: PinsState = {
  chatId: '',
  lines: [],
  at: 0,
  open: false,
  loading: false,
  unpinning: false,
  asking: Option.none(),
}

export const pinMessages = {
  LoadedPins: {
    chatId: Schema.String,
    // The page after this one's start; the first when absent.
    from: Schema.optional(Schema.String),
    lines: Schema.Array(ChatLine),
    next: Schema.optional(Schema.String),
    error: Schema.optional(Schema.String),
  },
  ClickedPinnedList: { chatId: Schema.String },
  ClickedMorePins: {},
  ClickedPinnedRow: Target,
  ClosedPinnedList: {},
  ClickedUnpinAll: {},
  ConfirmedUnpinAll: {},
  ClosedUnpinAll: {},
  /** A message was pinned or unpinned from here. */
  ChangedPin: { chatId: Schema.String },
  UnpinnedAll: {
    chatId: Schema.String,
    error: Schema.optional(Schema.String),
  },
  AskedPin: Target,
  ToggledPinNotice: {},
  ConfirmedPin: {},
  ClosedPin: {},
}
