/** The messages of `replaceMedia.ts`, for `message.ts`. */
import * as Schema from 'effect/Schema'

import { ChatLine } from './chatFace'

export const replaceMediaMessages = {
  ChoseReplacement: {
    chatId: Schema.String,
    messageId: Schema.String,
    files: Schema.Array(Schema.instanceOf(File)),
  },
  ReplacedMedia: { chatId: Schema.String, line: ChatLine },
  FailedReplaceMedia: {
    chatId: Schema.String,
    messageId: Schema.String,
    error: Schema.String,
  },
}
