/** The shapes of a chat's key dialog (chatKey.ts): its model and messages. */
import * as Schema from 'effect/Schema'

/** What both sides of an encrypted chat compare (`ChatKey` in crates/core). */
export const ChatKey = Schema.Struct({
  state: Schema.Literals(['waiting', 'ready', 'ended']),
  groups: Schema.Array(Schema.String),
  picture: Schema.optional(Schema.Array(Schema.Number)),
  verified: Schema.optional(Schema.Boolean),
})
export type ChatKey = typeof ChatKey.Type

export const ChatKeyPanel = Schema.Struct({
  chatId: Schema.String,
  title: Schema.String,
  // `Loading`: asked, or a chat is being started or ended.
  status: Schema.Literals(['Loading', 'Loaded', 'Failed']),
  // None: not encrypted end to end.
  key: Schema.Option(ChatKey),
  note: Schema.String,
  // Ending is asked about first.
  ending: Schema.Boolean,
})
export type ChatKeyPanel = typeof ChatKeyPanel.Type

export const chatKeyMessages = {
  ClickedChatKey: { chatId: Schema.String },
  LoadedChatKey: { chatId: Schema.String, key: Schema.Option(ChatKey) },
  FailedChatKey: { chatId: Schema.String, error: Schema.String },
  ClosedChatKey: {},
  ClickedStartSecretChat: {},
  ClickedEndSecretChat: {},
  AnsweredEndSecretChat: { yes: Schema.Boolean },
}
