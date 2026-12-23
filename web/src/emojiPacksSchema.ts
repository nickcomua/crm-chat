/*
 * Custom emoji to write with, by the place they are from (emojiPacks.ts).
 * Schemas only, for `main.ts` and `message.ts`.
 */
import * as Schema from 'effect/Schema'

import { CustomEmoji } from './chatFace'

/** One of a pack (crates/core's `PackEmoji`): `insert` writes it. */
export const PackEmoji = Schema.Struct({
  emoji: CustomEmoji,
  name: Schema.String,
  insert: Schema.String,
})
export type PackEmoji = typeof PackEmoji.Type

export const EmojiPack = Schema.Struct({
  id: Schema.String,
  title: Schema.String,
  emoji: Schema.Array(PackEmoji),
})
export type EmojiPack = typeof EmojiPack.Type

/** What can be written in one chat; `chatId` is empty before any is asked. */
export const EmojiPacks = Schema.Struct({
  chatId: Schema.String,
  packs: Schema.Array(EmojiPack),
})
export type EmojiPacks = typeof EmojiPacks.Type

export const NO_PACKS: EmojiPacks = { chatId: '', packs: [] }

/** The emoji panel's tab for a pack; its own sections are plain names. */
export const packTab = (id: string): string => `pack:${id}`

export const emojiPackMessages = {
  LoadedEmojiPacks: {
    chatId: Schema.String,
    packs: Schema.Array(EmojiPack),
  },
  ClickedPackEmoji: { insert: Schema.String },
}
