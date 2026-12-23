/* The texts of unsentTexts.ts, as the page's messages carry them. */
import * as Schema from 'effect/Schema'

import { SendOptions } from './sendOptions'

/** A text that did not go before the app closed. `sure`: its chat could be
 *  looked at. */
export const UnsentText = Schema.Struct({
  chatId: Schema.String,
  text: Schema.String,
  replyTo: Schema.optional(Schema.String),
  /** The part it answers, or the other chat it answers in. */
  answers: Schema.optional(SendOptions),
  scheduled: Schema.Boolean,
  sure: Schema.Boolean,
})
export type UnsentText = typeof UnsentText.Type
