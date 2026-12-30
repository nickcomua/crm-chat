/** What happens where a chat of several own accounts asks for one of them
 *  (writer.ts). A type of its own: TypeScript refuses unions of more than a
 *  thousand kinds, which the app's `Message` is close to. */
import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'

export const WriterMessage = UiSchema.TaggedEnum({
  // The photo at the message field: its menu opens, or closes.
  ClickedWriter: {},
  // The chat goes on as another account, which has it under this id.
  ChoseWriter: { chatId: Schema.String },
  // Leaving a group: this account, or all that are in it.
  ToggledDeleteEverywhere: {},
})
export type WriterMessage = typeof WriterMessage.Type

export const writerMessages = {
  GotWriterMessage: { message: WriterMessage },
}
