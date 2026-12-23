/**
 * A list of people and when each did something: who read a message
 * (`readBy`), who voted for a poll's option. Schemas only, so `message.ts`
 * can import it; `roster.ts` asks and draws.
 */
import * as Schema from 'effect/Schema'

import { Sender } from './chatFace'

/** Somebody, and when (crates/core `PersonAt`); 0 when that is not told. */
export const PersonAt = Schema.Struct({ who: Sender, at: Schema.Number })
export type PersonAt = typeof PersonAt.Type

/** What is asked: a message's readers, or an option's voters. */
export const RosterOf = Schema.Struct({
  chatId: Schema.String,
  messageId: Schema.String,
  // An option of the message's poll; none for the readers.
  optionId: Schema.optional(Schema.Number),
  title: Schema.String,
})
export type RosterOf = typeof RosterOf.Type

export const Roster = Schema.Struct({
  of: RosterOf,
  status: Schema.Literals(['Loading', 'Loaded']),
  people: Schema.Array(PersonAt),
  // Where the next page starts.
  next: Schema.optional(Schema.String),
  // Why the network does not say, or the failure.
  note: Schema.String,
})
export type Roster = typeof Roster.Type

export const rosterMessages = {
  ClickedRoster: { of: RosterOf },
  LoadedRoster: {
    of: RosterOf,
    people: Schema.Array(PersonAt),
    next: Schema.optional(Schema.String),
    note: Schema.String,
  },
  ClickedMoreRoster: {},
  ClickedRosterPerson: { who: Sender },
  ClosedRoster: {},
}
