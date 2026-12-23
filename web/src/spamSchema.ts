/*
 * The shapes of reporting spam (`reportSpam`, spam.ts), which `main.ts`,
 * `message.ts` and `accountPanelSchema.ts` add to their own.
 */
import * as Schema from 'effect/Schema'

/** A chat held as spam: its row (crates/core), as far as it is shown. */
export const SpamChat = Schema.Struct({
  id: Schema.String,
  title: Schema.String,
  text: Schema.String,
})
export type SpamChat = typeof SpamChat.Type

/** The chat asked about, and whether the network is being told. */
export const ReportingSpam = Schema.Struct({
  chatId: Schema.String,
  busy: Schema.Boolean,
  note: Schema.String,
})

export const spamMessages = {
  ClickedReportSpam: { chatId: Schema.String },
  ClosedReportSpam: {},
  ConfirmedReportSpam: {},
  ReportedSpam: { accountId: Schema.String, chatId: Schema.String },
  FailedReportSpam: { chatId: Schema.String, error: Schema.String },
}
