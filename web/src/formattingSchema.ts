/**
 * What the page keeps while a part of a message is formatted
 * (`formatting.ts`), and its messages. Schemas only, for `main.ts` and
 * `message.ts`.
 */
import * as Schema from 'effect/Schema'

export const FormatKind = Schema.Literals([
  'bold',
  'italic',
  'underline',
  'strike',
  'code',
  'spoiler',
  'quote',
  'link',
])
export type FormatKind = typeof FormatKind.Type

/** The address asked for, and the text it is for. */
export const LinkField = Schema.Struct({
  start: Schema.Number,
  end: Schema.Number,
  address: Schema.String,
  // Tried, and it is no address.
  wrong: Schema.Boolean,
})
export type LinkField = typeof LinkField.Type

export const formattingMessages = {
  ClickedFormat: { kind: FormatKind },
  UpdatedLinkAddress: { value: Schema.String },
  SubmittedLink: {},
  ClosedLinkField: {},
}
