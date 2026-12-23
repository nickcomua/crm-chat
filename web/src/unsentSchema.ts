/* The texts of unsentTexts.ts, as the page's messages carry them. */
import * as Schema from 'effect/Schema'

/** A text that did not go before the app closed. `sure`: its chat could be
 *  looked at. */
export const UnsentText = Schema.Struct({
  chatId: Schema.String,
  text: Schema.String,
  replyTo: Schema.optional(Schema.String),
  scheduled: Schema.Boolean,
  sure: Schema.Boolean,
})
export type UnsentText = typeof UnsentText.Type
