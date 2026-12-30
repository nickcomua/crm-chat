/*
 * What the account may write in the open chat (crates/core's `WriteRule`),
 * which `main.ts` and `message.ts` add to their own (writing.ts).
 */
import * as Schema from 'effect/Schema'

import { Closed } from './carriageSchema'

/** Kinds of message a chat may refuse, and what else its members may not. */
export const MemberRight = Schema.Literals([
  'Text',
  'Photos',
  'Videos',
  'Files',
  'Music',
  'Voice',
  'RoundVideo',
  'Stickers',
  'Polls',
  'Links',
  'Invite',
  'Pin',
  'ChangeInfo',
  'Topics',
])
export type MemberRight = typeof MemberRight.Type

export const WriteRule = Schema.Struct({
  closed: Schema.optional(Closed),
  refused: Schema.optional(Schema.Array(MemberRight)),
  // Slow mode: seconds between two messages; 0 when it does not bind.
  slow: Schema.Number,
  // When the next message may go, Unix seconds; 0: now.
  nextAt: Schema.Number,
})
export type WriteRule = typeof WriteRule.Type

/** The open chat's rule; `now` moves while slow mode makes one wait. */
export const Writing = Schema.Struct({
  chatId: Schema.String,
  rule: WriteRule,
  now: Schema.Number,
  // Counts what changed the rule: each time it is asked for again.
  asked: Schema.Number,
  // Chats that turned out to take nothing when they were opened: of several
  // own accounts in one, another is chosen (ones.ts).
  shut: Schema.optional(Schema.Array(Schema.String)),
  // Where and when the account wrote last: a rule that comes after it may
  // have been made before it.
  wrote: Schema.optional(
    Schema.Struct({ chatId: Schema.String, at: Schema.Number }),
  ),
})
export type Writing = typeof Writing.Type

export const writingMessages = {
  LoadedWriteRule: {
    chatId: Schema.String,
    rule: WriteRule,
    now: Schema.Number,
  },
  // A second of slow mode's wait went by.
  WaitedToWrite: { now: Schema.Number },
}
