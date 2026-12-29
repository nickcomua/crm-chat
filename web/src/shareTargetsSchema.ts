/** The chats in Android's share menu (shareTargets.ts). */
import * as Schema from 'effect/Schema'

export const ShareMode = Schema.Literals(['Off', 'Recent', 'Pinned', 'Chosen'])
export type ShareMode = typeof ShareMode.Type

/** The setting. The chosen ones stay while another way is on. */
export const ShareChats = Schema.Struct({
  mode: ShareMode,
  chosen: Schema.Array(Schema.String),
})
export type ShareChats = typeof ShareChats.Type

export const shareTargetMessages = {
  ChoseShareMode: { mode: ShareMode },
  ToggledShareChat: { chatId: Schema.String },
  MovedShareChatUp: { chatId: Schema.String },
  OpenedShareChats: {},
  UpdatedShareChatsQuery: { value: Schema.String },
  ClosedShareChats: {},
}
