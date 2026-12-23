/** What another app shares into this one (shareIn.ts). */
import * as Schema from 'effect/Schema'

export const Shared = Schema.Struct({
  text: Schema.String,
  files: Schema.Array(Schema.instanceOf(File)),
  /** Files that could not be read. */
  missing: Schema.Number,
  query: Schema.String,
})
export type Shared = typeof Shared.Type

export const shareInMessages = {
  SharedIn: {},
  GotShared: {
    text: Schema.String,
    files: Schema.Array(Schema.instanceOf(File)),
    missing: Schema.Number,
  },
  UpdatedSharedQuery: { value: Schema.String },
  ChoseSharedChat: { chatId: Schema.String },
  ClosedShared: {},
  ClickedAddShortcut: { chatId: Schema.String },
}
