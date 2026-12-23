/*
 * The shapes of what goes through a phone's carrier (`carrierTexts`,
 * carriage.ts): a message's and a chat's way, why a chat takes nothing, what
 * the Model keeps of each account's own word on it, and the messages, which
 * `chatFace.ts`, `main.ts` and `message.ts` add to their own.
 */
import * as Schema from 'effect/Schema'

/** The way a message went, or a chat's next one goes (crates/core). */
export const Carriage = Schema.Literals(['Rcs', 'Sms', 'Mms'])
export type Carriage = typeof Carriage.Type

/**
 * Why nothing can be written in a chat: its sender takes no answers, it
 * goes through the carrier and the person has not allowed that ('RcsOff': as
 * every chat does while the phone has no RCS), or the chat
 * does not take it from this account (writing.ts).
 */
export const Closed = Schema.Literals([
  'NoReplies',
  'CarrierOff',
  'RcsOff',
  'AdminsOnly',
  'Restricted',
  'NotMember',
  'TopicClosed',
  'Blocked',
  'Gone',
  'ContactsOnly',
])
export type Closed = typeof Closed.Type

/** Whether an account may send SMS and MMS, as far as the page knows. */
export const CarrierState = Schema.Struct({
  // Absent until the client said it.
  on: Schema.optional(Schema.Boolean),
  // The person's change is on its way to the client.
  busy: Schema.Boolean,
  // Why it was not changed.
  note: Schema.String,
})
export type CarrierState = typeof CarrierState.Type

/** By account. */
export const CarrierStates = Schema.Record(Schema.String, CarrierState)

export const carriageMessages = {
  LoadedCarrierTexts: { accountId: Schema.String, on: Schema.Boolean },
  // The switch in Settings, Accounts, and the button in a closed chat.
  ClickedCarrierTexts: { accountId: Schema.String, on: Schema.Boolean },
  ChangedCarrierTexts: { accountId: Schema.String, on: Schema.Boolean },
  FailedCarrierTexts: { accountId: Schema.String, error: Schema.String },
}
