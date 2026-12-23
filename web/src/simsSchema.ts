/*
 * The shapes of a phone's SIM cards (`simCards`, sims.ts), which
 * `chatFace.ts`, `main.ts` and `message.ts` add to their own.
 */
import * as Schema from 'effect/Schema'

import { Carriage, Closed } from './carriageSchema'

/** A SIM card that chats can go by (crates/core). */
export const SimCard = Schema.Struct({
  id: Schema.String,
  name: Schema.String,
  number: Schema.optional(Schema.String),
  // Absent: the phone does not say.
  rcs: Schema.optional(Schema.Boolean),
})
export type SimCard = typeof SimCard.Type

/** The choice of a card, unfolded above a chat's message field. */
export const SimPick = Schema.Struct({
  chatId: Schema.String,
  // Absent until the client named them.
  cards: Schema.optional(Schema.Array(SimCard)),
  busy: Schema.Boolean,
  note: Schema.String,
})
export type SimPick = typeof SimPick.Type

export const simMessages = {
  ClickedSimCards: { chatId: Schema.String },
  LoadedSimCards: { chatId: Schema.String, cards: Schema.Array(SimCard) },
  ChoseSimCard: { chatId: Schema.String, sim: Schema.String },
  ChangedSimCard: {
    chatId: Schema.String,
    // How the chat goes with it.
    sim: Schema.optional(SimCard),
    carriage: Schema.optional(Carriage),
    closed: Schema.optional(Closed),
  },
  FailedSimCards: { chatId: Schema.String, error: Schema.String },
}
