/**
 * Starred messages (`starMessages`). Schemas only, so `message.ts` can
 * import it; `stars.ts` does the rest.
 */
import * as Schema from 'effect/Schema'

import { ChatLine } from './chatFace'

const Target = { chatId: Schema.String, messageId: Schema.String }

export const StarredLine = Schema.Struct({
  chatId: Schema.String,
  line: ChatLine,
})

/** The open list: whose, and what is in it. */
export const StarsState = Schema.Struct({
  accountId: Schema.String,
  found: Schema.Array(StarredLine),
  loading: Schema.Boolean,
  error: Schema.optional(Schema.String),
})
export type StarsState = typeof StarsState.Type

export const starMessages = {
  // A message's Star, and Remove star.
  ClickedStar: { ...Target, starred: Schema.Boolean },
  FailedStar: { ...Target, starred: Schema.Boolean, error: Schema.String },
  // The menu's Starred messages.
  ClickedStarred: {},
  LoadedStarred: {
    accountId: Schema.String,
    found: Schema.Array(StarredLine),
    error: Schema.optional(Schema.String),
  },
  ClickedStarredRow: Target,
  ClosedStarred: {},
}
