import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { ChatLine } from './chatFace'
/**
 * What reaches over networks (crates/share), as the page asks for it:
 * messages sent on to chats of any account, and the app's own stickers. Also
 * their part of the Model and of the page's messages; what they do is in
 * `forward.ts` and `stickerShelf.ts`.
 *
 * Both shells answer one command, `across`, with the name of what is wanted
 * and its arguments (desktop/src/share.rs, crates/telegram-web).
 */
import { type SendOptions, sendOptionsArg } from './sendOptions'
import {
  StickerItem,
  StickerPack,
  type TdMessage,
  accountCall,
  invoke,
  messagesFrom,
  networkOf,
} from './telegram'

const across = (command: string, args: Record<string, unknown>) =>
  invoke('across', { command, args })

/** A chat, or an account of a network when `chat` is not given. */
const at = (accountId: string, chat = '') => ({
  network: networkOf(accountId),
  account: accountId,
  chat,
})

const unreadable = () => new Error('REQUEST_FAILED')

/** `value` as `schema`, or a failed request. */
const readAs = <A>(schema: Schema.Codec<A, unknown>, value: unknown): A =>
  Option.getOrThrowWith(Schema.decodeUnknownOption(schema)(value), unreadable)

// Sending messages on.

/** A message as the client gave it, from its line in the thread. */
const messageOf = (line: ChatLine) => ({
  id: line.id ?? '',
  text: line.text,
  entities: line.entities ?? [],
  outgoing: line.mine,
  date: line.date ?? 0,
  ...(line.media === undefined ? {} : { media: line.media }),
  ...(line.deleted === true ? { deleted: true } : {}),
  ...(line.sending === true ? { sending: { _tag: 'Pending' } } : {}),
  ...(line.album === undefined ? {} : { album: line.album }),
  ...(line.poll === undefined ? {} : { poll: line.poll }),
  ...(line.location === undefined ? {} : { location: line.location }),
  ...(line.contacts === undefined ? {} : { contacts: line.contacts }),
  ...(line.scheduled === undefined ? {} : { scheduled: line.scheduled }),
  ...(line.linkPreview === undefined ? {} : { linkPreview: line.linkPreview }),
  ...(line.linkMedia === undefined ? {} : { linkMedia: line.linkMedia }),
})

/** How messages go on (crates/core `ForwardHow`), and words ahead of them. */
export const ForwardHow = Schema.Struct({
  hideSender: Schema.Boolean,
  hideCaption: Schema.Boolean,
  comment: Schema.String,
})
export type ForwardHow = typeof ForwardHow.Type

export const plainForward: ForwardHow = {
  hideSender: false,
  hideCaption: false,
  comment: '',
}

const Failure = Schema.Struct({ message: Schema.String, error: Schema.String })
export type Failure = typeof Failure.Type

/** Sends messages of one chat to another, on any account. */
export const forwardAcross = async (
  job: string,
  from: { readonly accountId: string; readonly chatId: string },
  to: { readonly accountId: string; readonly chatId: string },
  lines: ReadonlyArray<ChatLine>,
  { hideSender, hideCaption, comment }: ForwardHow = plainForward,
): Promise<{
  readonly sent: ReadonlyArray<TdMessage>
  readonly failed: ReadonlyArray<Failure>
}> => {
  const outcome = readAs(
    Schema.Struct({
      sent: Schema.Array(Schema.Unknown),
      failed: Schema.Array(Failure),
    }),
    await across('forward_across', {
      job,
      from: at(from.accountId, from.chatId),
      to: at(to.accountId, to.chatId),
      messages: lines.map(messageOf),
      how: { hideSender, hideCaption },
      comment,
    }),
  )
  return { sent: messagesFrom(outcome.sent), failed: outcome.failed }
}

/**
 * How far messages on their way are: how many are done, and whether the next
 * one's file comes here (`fetch`) or everything goes there (`send`).
 */
export const ForwardStage = Schema.Struct({
  done: Schema.Number,
  of: Schema.Number,
  step: Schema.Literals(['fetch', 'send']),
  // The file being fetched, among the first chat's account's.
  file: Schema.optional(Schema.Number),
})
export type ForwardStage = typeof ForwardStage.Type

export const forwardStage = async (
  job: string,
): Promise<ForwardStage | undefined> =>
  Option.getOrUndefined(
    Schema.decodeUnknownOption(ForwardStage)(
      await across('forward_stage', { job }),
    ),
  )

/** Messages on their way to one chat, or refused by it. */
export const ForwardRun = Schema.Struct({
  job: Schema.String,
  from: Schema.Struct({ accountId: Schema.String, chatId: Schema.String }),
  to: Schema.Struct({ accountId: Schema.String, chatId: Schema.String }),
  title: Schema.String,
  lines: Schema.Array(ChatLine),
  how: ForwardHow,
  state: Schema.Literals(['Sending', 'Sent', 'Failed']),
  stage: Schema.optional(ForwardStage),
  // The messages that did not go (their ids), and why.
  failed: Schema.Array(Failure),
})
export type ForwardRun = typeof ForwardRun.Type

/** The chat picker for forwarding, open. */
export const ForwardPicker = Schema.Struct({
  fromChatId: Schema.String,
  messageIds: Schema.Array(Schema.String),
  query: Schema.String,
  // The chats picked, when they are to be several.
  picked: Schema.Array(Schema.String),
  how: ForwardHow,
  // A link to send rather than messages: a post's (stories.ts).
  text: Schema.optional(Schema.String),
})

// Stickers.

/** A sticker kept in the app: `key` names its file (crates/stickers). */
export const KeptSticker = Schema.Struct({
  key: Schema.String,
  mime: Schema.String,
  emoji: Schema.String,
  name: Schema.String,
  // The network it came from.
  network: Schema.String,
})
export type KeptSticker = typeof KeptSticker.Type

/** The app's own stickers: the saved ones, and those sent lately. */
export const StickerShelf = Schema.Struct({
  saved: Schema.Array(KeptSticker),
  recent: Schema.Array(KeptSticker),
})
export type StickerShelf = typeof StickerShelf.Type

export const emptyShelf: StickerShelf = { saved: [], recent: [] }

export const stickerShelf = async (): Promise<StickerShelf> =>
  readAs(StickerShelf, await across('sticker_shelf', {}))

export const saveSticker = async (
  accountId: string,
  sticker: StickerItem,
): Promise<void> => {
  await across('sticker_save', { from: at(accountId), sticker })
}

export const removeSticker = async (key: string): Promise<void> => {
  await across('sticker_remove', { key })
}

/** An object URL of a kept sticker's file. */
export const keptUrl = async (key: string, mime: string): Promise<string> => {
  const value = readAs(Schema.String, await across('sticker_file', { key }))
  const bytes = Uint8Array.from(atob(value), char => char.charCodeAt(0))
  return URL.createObjectURL(new Blob([bytes], { type: mime }))
}

/** A sticker to send: a kept one, or one an account has. */
export const StickerChoice = Schema.Union([
  Schema.Struct({ key: Schema.String }),
  Schema.Struct({ accountId: Schema.String, sticker: StickerItem }),
])
export type StickerChoice = typeof StickerChoice.Type

export const sendAnySticker = async (
  accountId: string,
  chatId: string,
  choice: StickerChoice,
  replyTo?: string,
  options?: SendOptions,
): Promise<TdMessage> => {
  const sent = messagesFrom([
    await across('sticker_send', {
      to: at(accountId, chatId),
      ...(replyTo === undefined ? {} : { replyTo }),
      ...(options === undefined ? {} : { options: sendOptionsArg(options) }),
      ...('key' in choice
        ? { key: choice.key }
        : { from: at(choice.accountId), sticker: choice.sticker }),
    }),
  ])[0]
  if (sent === undefined) {
    throw unreadable()
  }
  return sent
}

/** An account's own stickers with this emoji, or named so. */
export const searchStickers = async (
  accountId: string,
  query: string,
): Promise<ReadonlyArray<StickerItem>> =>
  readAs(
    Schema.Array(StickerItem),
    await accountCall(accountId, 'search_stickers', { query }),
  )

/** An account's sticker packs. */
export const AccountPacks = Schema.Struct({
  accountId: Schema.String,
  packs: Schema.Array(StickerPack),
})
export type AccountPacks = typeof AccountPacks.Type

/** Stickers found, of one account. */
export const FoundStickers = Schema.Struct({
  accountId: Schema.String,
  stickers: Schema.Array(StickerItem),
})

/** The panel's stickers besides the open chat's account's own. */
export const ShelfState = Schema.Struct({
  shelf: StickerShelf,
  // The other accounts' packs.
  others: Schema.Array(AccountPacks),
  query: Schema.String,
  // What the accounts found for `query`.
  found: Schema.Array(FoundStickers),
  // Saved stickers are being removed: a tap takes one away.
  removing: Schema.Boolean,
})
export type ShelfState = typeof ShelfState.Type

export const emptyShelfState: ShelfState = {
  shelf: emptyShelf,
  others: [],
  query: '',
  found: [],
  removing: false,
}

/** The page's messages for all this (spread into `Message`). */
export const acrossMessages = {
  // The forward picker: a chat picked among several, and off it goes.
  ToggledForwardChat: { chatId: Schema.String },
  ClickedForwardPicked: {},
  ChoseForwardHow: { how: ForwardHow },
  GotForwardStage: {
    job: Schema.String,
    stage: Schema.optional(ForwardStage),
  },
  FinishedForward: {
    job: Schema.String,
    sent: Schema.Array(ChatLine),
    failed: Schema.Array(Failure),
  },
  // It could not even start.
  FailedForward: { job: Schema.String, error: Schema.String },
  ClickedRetryForward: { job: Schema.String },
  DismissedForward: { job: Schema.String },
  // The app's own stickers, and the other accounts'.
  LoadedShelf: { shelf: StickerShelf },
  LoadedOtherPacks: {
    accountId: Schema.String,
    packs: Schema.Array(StickerPack),
  },
  LoadedOtherPack: { accountId: Schema.String, pack: StickerPack },
  ClickedAnySticker: { choice: StickerChoice },
  UpdatedStickerQuery: { value: Schema.String },
  FoundAccountStickers: {
    query: Schema.String,
    accountId: Schema.String,
    stickers: Schema.Array(StickerItem),
  },
  ClickedSaveSticker: { chatId: Schema.String, messageId: Schema.String },
  SavedSticker: {},
  FailedShelf: { error: Schema.String },
  ToggledRemoveStickers: {},
  ClickedRemoveSticker: { key: Schema.String },
}
