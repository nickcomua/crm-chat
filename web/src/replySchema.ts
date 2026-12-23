/**
 * What the composer answers (`replying.ts`), and its messages. Schemas only,
 * for `main.ts` and `message.ts`.
 */
import * as Schema from 'effect/Schema'

import { Quote } from './sendOptions'

/** The message answered in `chatId`, or a part of it. */
export const ReplyTarget = Schema.Struct({
  chatId: Schema.String,
  messageId: Schema.String,
  // The message's own chat, when that is another one.
  from: Schema.optional(Schema.String),
  quote: Schema.optional(Quote),
})
export type ReplyTarget = typeof ReplyTarget.Type

/** The dialog about the answer: which part, or in which other chat. */
export const ReplyDialog = Schema.Struct({
  step: Schema.Literals(['Part', 'Chats']),
  query: Schema.String,
})
export type ReplyDialog = typeof ReplyDialog.Type

export const replyMessages = {
  // The message's menu: with a part of its text chosen, that is answered at
  // once; else the dialog asks for the part.
  ClickedReplyPart: { chatId: Schema.String, messageId: Schema.String },
  FoundChosenPart: {
    chatId: Schema.String,
    messageId: Schema.String,
    text: Schema.String,
  },
  // The bar above the message field.
  OpenedReplyDialog: {},
  ClosedReplyDialog: {},
  ClickedUsePart: {},
  // Nothing chosen (an empty text): the whole message.
  ChosePart: { quote: Quote },
  ClickedReplyElsewhere: {},
  UpdatedReplyQuery: { value: Schema.String },
  ChoseReplyChat: { chatId: Schema.String },
}
