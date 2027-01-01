import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'
import QRCode from 'qrcode'

import { type ActivityKind, ChatActivity } from './activity'
import { Carriage, Closed } from './carriageSchema'
import {
  BackfillStatus,
  Badge,
  BigEmoji,
  type ChatLine,
  Connection,
  CustomEmoji,
  Entity,
  Folder,
  ForwardInfo,
  LinkMedia,
  LinkPreview,
  LiveEvent,
  Media,
  type MediaKind,
  Presence,
  ProfileInfo,
  Reaction,
  Reply,
  SavedTopic,
  Sender,
  ServiceEvent,
  type SharedTab,
  StoredFace,
  TopicInfo,
  TopicState,
  clockTime,
} from './chatFace'
import { diag, since } from './diag'
import { ChatKeyboard, Extras, extrasAreIt } from './extrasSchema'
import type { Chat } from './generated/core'
import { type LinkAnswer, LinkSite } from './linkMedia'
import type { LoginMethod } from './login'
import { NO_SIZE, STILL_SIDE, type Still, factsOf } from './mediaFacts'
import { MessageDetails } from './messageInfo'
import { Network, ReportedFeatures } from './networks'
import { isOne } from './one'
import { Contact, Location } from './places'
import { HEAD_BYTES } from './playable'
import { Poll } from './poll'
import { Reach, noReach } from './reachSchema'
import { howFields } from './sendHow'
import { Schedule, type SendOptions, sendOptionsArg } from './sendOptions'
import { SimCard } from './simsSchema'
import { musicType, readTags, smallCover } from './songTags'
import { wasmInvoke } from './telegramWasm'
import {
  PIECE_BYTES,
  type SendPiece,
  dropPart,
  inOrder,
  readBase64,
  streamFile,
  withinAfter,
} from './upload'
import { onWebKitGtk } from './webKitGtk'
import { type GetPiece, fileOfStream, webStreamUrl } from './webStream'
import { t, told } from './words'

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null

type Invoke = (
  command: string,
  args?: Record<string, unknown>,
) => Promise<unknown>

export const tauriInvoke = (): Invoke | undefined => {
  const internals: unknown = Reflect.get(globalThis, '__TAURI_INTERNALS__')
  if (!isRecord(internals)) {
    return undefined
  }
  const invoke: unknown = Reflect.get(internals, 'invoke')
  if (typeof invoke !== 'function') {
    return undefined
  }
  return (command, args) => Promise.resolve(invoke(command, args))
}

// Both shells run the same Rust client (crates/telegram) behind the same
// commands: the desktop through Tauri, the browser in a wasm module.
export const invoke: Invoke = (command, args) =>
  (tauriInvoke() ?? wasmInvoke)(command, args)

/** Whether the page runs in the desktop or Android app, not a browser. */
export const inApp = (): boolean => tauriInvoke() !== undefined

// The network of each account the page has met, by account id: learned from
// the account itself (`decodeAccount`), or when its login begins. An id not
// met yet is a Telegram login on its way.
const accountNetworks = new Map<string, Network>()

/** The network an account is on. */
export const networkOf = (id: string): Network =>
  accountNetworks.get(id) ?? 'telegram'

/**
 * The shell command that does `name` for an account: its network's name and
 * `name` (`telegram_messages` for a Telegram account, `whatsapp_messages` for
 * a WhatsApp one). Every network's client answers with the same arguments
 * and the same result shapes (desktop/src/networks.rs).
 */
export const commandFor = (id: string, name: string): string =>
  `${networkOf(id)}_${name}`

/** Runs `name` for an account on its network's client, with `id` added. */
export const accountCall = (
  id: string,
  name: string,
  args: Record<string, unknown> = {},
): Promise<unknown> => invoke(commandFor(id, name), { id, ...args })

/** `invoke` for one account, by command name without its network. */
const accountInvoke =
  (id: string): Invoke =>
  (name, args) =>
    invoke(commandFor(id, name), args)

/**
 * A piece of a picked file for an account's client as its bytes
 * (desktop/src/dispatch.rs, `piece`), in the Linux app; none elsewhere.
 */
const rawPiece = (id: string): SendPiece | undefined => {
  const internals: unknown = Reflect.get(globalThis, '__TAURI_INTERNALS__')
  const call: unknown = isRecord(internals)
    ? Reflect.get(internals, 'invoke')
    : undefined
  return typeof call !== 'function' || !onWebKitGtk()
    ? undefined
    : (bytes, offset, part) =>
        Promise.resolve(
          call(commandFor(id, 'upload_part'), bytes, {
            headers: {
              'piece-account': id,
              'piece-offset': String(offset),
              ...(part === undefined ? {} : { 'piece-part': part }),
            },
          }),
        )
}

/**
 * The networks this shell has a client for. The browser has Telegram only;
 * the desktop and Android apps say which (desktop/src/networks.rs), and say
 * Telegram until then.
 */
export const shellNetworks = async (): Promise<ReadonlyArray<Network>> => {
  const tauri = tauriInvoke()
  if (tauri === undefined) {
    return ['telegram']
  }
  const listed = Schema.decodeUnknownOption(Schema.Array(Network))(
    await tauri('networks').catch(() => undefined),
  )
  return Option.getOrElse(listed, () => ['telegram' as const])
}

const decodeReported = Schema.decodeUnknownOption(ReportedFeatures)

/**
 * What the shell's networks on the Rust trait have
 * (desktop/src/dispatch.rs, `network_capabilities`). The page prefers it to
 * its own table (`can`, networks.ts). None in the browser, or for a row the
 * page cannot read (a network it does not know, such as a test build's mock).
 */
export const shellFeatures = async (): Promise<
  ReadonlyArray<ReportedFeatures>
> => {
  const tauri = tauriInvoke()
  if (tauri === undefined) {
    return []
  }
  const value: unknown = await tauri('network_capabilities').catch(() => [])
  return Array.isArray(value)
    ? value.flatMap(row => Option.toArray(decodeReported(row)))
    : []
}

const failed = (): Error =>
  new Error(t('Telegram could not complete the request.'))

const stringField = (value: Record<string, unknown>, key: string): string => {
  const field = value[key]
  if (typeof field !== 'string') {
    throw failed()
  }
  return field
}

const decodeNetwork = Schema.decodeUnknownOption(Network)

const decodeReach = Schema.decodeUnknownOption(Reach)

const decodeAccount = (value: unknown): Account => {
  if (
    !isRecord(value) ||
    typeof value['id'] !== 'string' ||
    typeof value['title'] !== 'string' ||
    !Array.isArray(value['chats'])
  ) {
    throw failed()
  }
  // Every account says its network (crates/core's `Account`).
  const network = Option.getOrElse(
    decodeNetwork(value['network']),
    () => 'telegram' as const,
  )
  accountNetworks.set(value['id'], network)
  const chats = value['chats'].flatMap((chat): Array<Chat> => {
    if (
      !isRecord(chat) ||
      typeof chat['id'] !== 'string' ||
      typeof chat['title'] !== 'string'
    ) {
      return []
    }
    const kind = chat['kind']
    if (
      kind !== 'Dialog' &&
      kind !== 'Group' &&
      kind !== 'Channel' &&
      kind !== 'Saved'
    ) {
      return []
    }
    return [{ id: chat['id'], title: chat['title'], kind }]
  })
  const text = (key: string): string =>
    typeof value[key] === 'string' ? value[key] : ''
  return {
    id: value['id'],
    title: value['title'],
    network,
    chats,
    user: text('user'),
    handle: text('handle'),
    reach: Option.getOrElse(decodeReach(value['reach']), () => noReach),
    added: typeof value['added'] === 'number' ? value['added'] : 0,
  }
}

const decodeAuth = async (value: unknown): Promise<AuthResult> => {
  if (!isRecord(value) || typeof value['_tag'] !== 'string') {
    throw failed()
  }
  if (value['_tag'] === 'Code') {
    return { _tag: 'Code', id: stringField(value, 'id') }
  }
  if (value['_tag'] === 'Email') {
    return { _tag: 'Email', id: stringField(value, 'id') }
  }
  if (value['_tag'] === 'EmailCode') {
    return {
      _tag: 'EmailCode',
      id: stringField(value, 'id'),
      address: stringField(value, 'address'),
    }
  }
  if (value['_tag'] === 'Password') {
    return { _tag: 'Password', id: stringField(value, 'id') }
  }
  if (value['_tag'] === 'Qr') {
    return {
      _tag: 'Qr',
      id: stringField(value, 'id'),
      image: await QRCode.toDataURL(stringField(value, 'link')),
    }
  }
  if (value['_tag'] === 'Window') {
    return { _tag: 'Window', id: stringField(value, 'id') }
  }
  if (value['_tag'] === 'Emoji') {
    return {
      _tag: 'Emoji',
      id: stringField(value, 'id'),
      emoji: stringField(value, 'emoji'),
    }
  }
  if (value['_tag'] === 'PairCode') {
    return {
      _tag: 'PairCode',
      id: stringField(value, 'id'),
      code: stringField(value, 'code'),
    }
  }
  if (value['_tag'] === 'Authorized') {
    const account = decodeAccount(value['account'])
    return {
      _tag: 'Authorized',
      account,
      faces: await accountFaces(account.id),
    }
  }
  throw failed()
}

export const desktopFailure = (error: unknown): string => {
  const message =
    typeof error === 'string'
      ? error
      : error instanceof Error
        ? error.message
        : isRecord(error) && typeof error['message'] === 'string'
          ? error['message']
          : ''
  if (message.includes('EMAIL_NOT_ALLOWED')) {
    return t('Telegram does not take this e-mail address. Enter another one.')
  }
  if (message.includes('EMAIL_INVALID')) {
    return t('The e-mail address is incorrect. Try again.')
  }
  if (message.includes('EMAIL_VERIFY_EXPIRED')) {
    return t('The code expired. Cancel and start again.')
  }
  // A code from an app, a phone or an e-mail (PHONE_CODE_INVALID,
  // CODE_INVALID).
  if (message.includes('CODE_INVALID')) {
    return t('The code is incorrect. Try again.')
  }
  if (message.includes('PHONE_CODE_EXPIRED')) {
    return t('The code expired. Cancel and start again.')
  }
  if (message.includes('PASSWORD_HASH_INVALID')) {
    return t('The password is incorrect. Try again.')
  }
  if (message.includes('FLOOD_WAIT')) {
    return t('Telegram requires a wait before trying again.')
  }
  if (message.includes('API_ID_INVALID')) {
    return t('Check your Telegram API ID and hash.')
  }
  if (message.includes('PHONE_NUMBER_INVALID')) {
    return t('Enter your phone number with its country code.')
  }
  if (message !== '') {
    return told(message)
  }
  return t(
    'Telegram could not complete the request. Retry or cancel and start again.',
  )
}

/**
 * A page of a chat's history, oldest first: the newest messages, or with
 * `before` (a message id) the page older than it. Empty at the chat's start.
 */
/** A message as crates/telegram sends it. */
export const TdMessage = Schema.Struct({
  id: Schema.String,
  text: Schema.String,
  label: Schema.optional(Schema.Boolean),
  typed: Schema.optional(Schema.String),
  entities: Schema.optional(Schema.Array(Entity)),
  bigEmoji: Schema.optional(BigEmoji),
  outgoing: Schema.Boolean,
  date: Schema.Number,
  media: Schema.optional(Media),
  sending: Schema.optional(
    UiSchema.TaggedEnum({
      Pending: {},
      Failed: { error: Schema.String, retry: Schema.Boolean },
    }),
  ),
  sender: Schema.optional(Sender),
  reply: Schema.optional(Reply),
  forward: Schema.optional(ForwardInfo),
  album: Schema.optional(Schema.String),
  edited: Schema.optional(Schema.Boolean),
  reactions: Schema.optional(Schema.Array(Reaction)),
  earlier: Schema.optional(Schema.Array(Schema.String)),
  deleted: Schema.optional(Schema.Boolean),
  expired: Schema.optional(Schema.Boolean),
  pinned: Schema.optional(Schema.Boolean),
  thread: Schema.optional(Schema.String),
  comments: Schema.optional(Schema.Number),
  poll: Schema.optional(Poll),
  location: Schema.optional(Location),
  contacts: Schema.optional(Schema.Array(Contact)),
  scheduled: Schema.optional(Schedule),
  linkPreview: Schema.optional(LinkPreview),
  linkMedia: Schema.optional(LinkMedia),
  carriage: Schema.optional(Carriage),
  extras: Schema.optional(Extras),
  service: Schema.optional(ServiceEvent),
  unshown: Schema.optional(Schema.String),
  shared: Schema.optional(Schema.Boolean),
  views: Schema.optional(Schema.Number),
  author: Schema.optional(Schema.String),
})
export type TdMessage = typeof TdMessage.Type

const decodeMessage = Schema.decodeUnknownOption(TdMessage)

export const messageOrFail = (value: unknown): TdMessage =>
  Option.getOrThrowWith(decodeMessage(value), failed)

/**
 * A message as a thread line. Media shows its caption under it; the text of
 * a media message without one is only a label ("Photo") for previews.
 */
export const lineFrom = (message: TdMessage): ChatLine => ({
  id: message.id,
  date: message.date,
  text: message.media === undefined ? message.text : message.media.caption,
  ...(message.label === true && message.media === undefined
    ? { label: true }
    : {}),
  ...(message.typed === undefined ? {} : { typed: message.typed }),
  ...(message.entities === undefined || message.entities.length === 0
    ? {}
    : { entities: message.entities }),
  ...(message.bigEmoji === undefined ? {} : { bigEmoji: message.bigEmoji }),
  mine: message.outgoing,
  time: clockTime(message.date),
  ...(message.media === undefined ? {} : { media: message.media }),
  // Still on its way (also after a reload mid-upload), or refused.
  ...(message.sending?._tag === 'Pending' ? { sending: true } : {}),
  ...(message.sending?._tag === 'Failed'
    ? { failed: { error: message.sending.error, retry: message.sending.retry } }
    : {}),
  ...(message.sender === undefined || message.outgoing
    ? {}
    : { sender: message.sender }),
  ...(message.reply === undefined ? {} : { reply: message.reply }),
  ...(message.forward === undefined ? {} : { forward: message.forward }),
  ...(message.album === undefined ? {} : { album: message.album }),
  ...(message.edited === true ? { edited: true } : {}),
  ...(message.reactions === undefined || message.reactions.length === 0
    ? {}
    : { reactions: message.reactions }),
  ...(message.earlier === undefined || message.earlier.length === 0
    ? {}
    : { earlier: message.earlier }),
  ...(message.deleted === true ? { deleted: true } : {}),
  ...(message.expired === true ? { expired: true } : {}),
  ...(message.pinned === true ? { pinned: true } : {}),
  ...(message.thread === undefined ? {} : { thread: message.thread }),
  ...(message.comments === undefined ? {} : { comments: message.comments }),
  ...(message.poll === undefined ? {} : { poll: message.poll }),
  ...(message.location === undefined ? {} : { location: message.location }),
  ...(message.contacts === undefined || message.contacts.length === 0
    ? {}
    : { contacts: message.contacts }),
  ...(message.scheduled === undefined ? {} : { scheduled: message.scheduled }),
  ...(message.linkPreview === undefined
    ? {}
    : { linkPreview: message.linkPreview }),
  ...(message.linkMedia === undefined ? {} : { linkMedia: message.linkMedia }),
  ...(message.carriage === undefined ? {} : { carriage: message.carriage }),
  ...(message.extras === undefined ? {} : { extras: message.extras }),
  ...(message.service === undefined ? {} : { service: message.service }),
  ...(message.unshown === undefined ? {} : { unshown: message.unshown }),
  ...(message.shared === true ? { shared: true } : {}),
  ...(message.views === undefined ? {} : { views: message.views }),
  ...(message.author === undefined ? {} : { author: message.author }),
})

/**
 * Whether a line has anything to show in the thread: text, media, a poll,
 * a place, contacts or a link's card (Instagram shares a reel without text). A scheduled message shows only in the chat's scheduled list.
 */
export const showable = (line: ChatLine): boolean =>
  line.scheduled === undefined &&
  (line.text !== '' ||
    line.media !== undefined ||
    line.poll !== undefined ||
    line.location !== undefined ||
    line.contacts !== undefined ||
    line.linkPreview !== undefined ||
    extrasAreIt(line.extras))

export const loadMessages = async (
  id: string,
  chatId: string,
  before?: string,
): Promise<Array<TdMessage>> => {
  const value = await accountCall(
    id,
    'messages',
    before === undefined ? { chatId } : { chatId, before },
  )
  return Array.isArray(value)
    ? value.flatMap(item => Option.toArray(decodeMessage(item)))
    : []
}

/**
 * Sends a text message, as a reply when `replyTo` is a message id; without
 * sound or scheduled with `options`.
 */
export const sendMessage = async (
  id: string,
  chatId: string,
  text: string,
  replyTo?: string,
  options?: SendOptions,
): Promise<TdMessage> =>
  messageOrFail(
    await accountCall(id, 'send_message', {
      chatId,
      text,
      ...(replyTo === undefined ? {} : { replyTo }),
      ...(options === undefined ? {} : { options: sendOptionsArg(options) }),
    }),
  )

/** Votes in a poll; no options takes the vote back (polls.rs). */
export const vote = async (
  id: string,
  chatId: string,
  messageId: string,
  optionIds: ReadonlyArray<number>,
): Promise<void> => {
  await accountCall(id, 'vote', { chatId, messageId, optionIds })
}

/** Closes a poll this account sent. */
export const stopPoll = async (
  id: string,
  chatId: string,
  messageId: string,
): Promise<void> => {
  await accountCall(id, 'stop_poll', { chatId, messageId })
}

/** Sends a poll or a quiz (crates/core's `NewPoll`). */
export const sendPoll = async (
  id: string,
  chatId: string,
  poll: {
    readonly question: string
    readonly options: ReadonlyArray<string>
    readonly anonymous: boolean
    readonly multiple: boolean
    readonly quiz: boolean
    readonly duration: number
    readonly correct?: number | undefined
    readonly explanation?: string | undefined
    // Others may add options; more about it; a picture for it, and one for
    // each option.
    readonly open?: boolean | undefined
    readonly about?: string | undefined
    readonly photo?: File | undefined
    readonly optionPhotos?: ReadonlyArray<File | null> | undefined
  },
): Promise<TdMessage> => {
  const { photo, optionPhotos = [], ...words } = poll
  const picture = (file: File | null) =>
    file === null ? Promise.resolve(null) : pictureUpload(id, file)
  return messageOrFail(
    await accountCall(id, 'send_poll', {
      chatId,
      poll: {
        ...words,
        ...(photo === undefined ? {} : { photo: await picture(photo) }),
        ...(optionPhotos.some(file => file !== null)
          ? { optionPhotos: await Promise.all(optionPhotos.map(picture)) }
          : {}),
      },
    }),
  )
}

/** A chat's scheduled messages, in the order they go out (schedule.rs). */
export const scheduledMessages = async (
  id: string,
  chatId: string,
): Promise<Array<TdMessage>> =>
  messagesFrom(await accountCall(id, 'scheduled_messages', { chatId }))

/** Moves a scheduled message to another time; none sends it now. */
export const reschedule = async (
  id: string,
  chatId: string,
  messageId: string,
  schedule: Schedule | undefined,
): Promise<void> => {
  await accountCall(id, 'reschedule', {
    chatId,
    messageId,
    ...(schedule === undefined
      ? {}
      : { schedule: sendOptionsArg({ schedule }).schedule }),
  })
}

export const messagesFrom = (value: unknown): Array<TdMessage> =>
  Array.isArray(value)
    ? value.flatMap(item => Option.toArray(decodeMessage(item)))
    : []

/** Replaces the text (or caption) of this account's message. */
export const editMessage = async (
  id: string,
  chatId: string,
  messageId: string,
  text: string,
): Promise<TdMessage> =>
  messageOrFail(
    await accountCall(id, 'edit_message', { chatId, messageId, text }),
  )

/** Adds or removes this account's reaction on a message. */
export const react = async (
  id: string,
  chatId: string,
  messageId: string,
  emoji: string,
  add: boolean,
): Promise<void> => {
  await accountCall(id, 'react', { chatId, messageId, emoji, add })
}

/** What may be done to a message, and the reactions its chat takes. */
export const MessageActions = Schema.Struct({
  canEdit: Schema.Boolean,
  canDeleteForAll: Schema.Boolean,
  canDeleteForSelf: Schema.Boolean,
  canReply: Schema.Boolean,
  canTranslate: Schema.Boolean,
  canPin: Schema.Boolean,
  // The chat's other messages that go when this one is deleted: on the
  // network they are one, which only goes whole.
  goesWith: Schema.optional(Schema.Array(Schema.String)),
  // Its picture or file can become another; who read it can be asked.
  canReplace: Schema.optional(Schema.Boolean),
  canSeeReaders: Schema.optional(Schema.Boolean),
  reactions: Schema.Array(Schema.String),
  // The list is all this message takes, also where any emoji goes elsewhere.
  onlyListedReactions: Schema.optional(Schema.Boolean),
})
export type MessageActions = typeof MessageActions.Type

export const messageActions = async (
  id: string,
  chatId: string,
  messageId: string,
): Promise<MessageActions> =>
  Option.getOrThrowWith(
    Schema.decodeUnknownOption(MessageActions)(
      await accountCall(id, 'message_actions', { chatId, messageId }),
    ),
    failed,
  )

/** A message's text in `language`, as Telegram translates it. */
export const translateMessage = async (
  id: string,
  chatId: string,
  messageId: string,
  language: string,
): Promise<string> => {
  const value = await accountCall(id, 'translate', {
    chatId,
    messageId,
    language,
  })
  if (!isRecord(value) || typeof value['text'] !== 'string') {
    throw failed()
  }
  return value['text']
}

/** The chat's pinned message (the newest, when several are). */
export const pinnedMessage = async (
  id: string,
  chatId: string,
): Promise<TdMessage | undefined> => {
  const value = await accountCall(id, 'pinned_message', { chatId })
  return value === null || value === undefined
    ? undefined
    : Option.getOrUndefined(decodeMessage(value))
}

/** Pins a message in its chat, or unpins it. */
export const setMessagePinned = async (
  id: string,
  chatId: string,
  messageId: string,
  pinned: boolean,
): Promise<void> => {
  await accountCall(id, 'set_message_pinned', { chatId, messageId, pinned })
}

/**
 * Shows "typing…", "recording a voice message…" and the like in the chat
 * for a few seconds; `Cancel` ends it (crates/telegram's typing.rs).
 */
export const sendChatAction = async (
  id: string,
  chatId: string,
  action: ActivityKind,
): Promise<void> => {
  await accountCall(id, 'chat_action', { chatId, action })
}

/** Whether the account shows as online. */
export const setOnline = async (id: string, online: boolean): Promise<void> => {
  await accountCall(id, 'set_online', { online })
}

/** Tells Telegram a voice or round video message was played. */
export const openContent = async (
  id: string,
  chatId: string,
  messageId: string,
): Promise<void> => {
  await accountCall(id, 'open_content', { chatId, messageId })
}

/** A page of a chat's shared media of one kind, newest first. */
export const sharedMedia = async (
  id: string,
  chatId: string,
  kind: Exclude<SharedTab, 'chats' | 'messages'>,
  from: string | undefined,
  topic: string | undefined,
): Promise<{ lines: Array<ChatLine>; next: string | undefined }> => {
  const value = await accountCall(id, 'shared_media', {
    chatId,
    kind,
    ...(from === undefined ? {} : { from }),
    ...(topic === undefined ? {} : { topic }),
  })
  const page = Option.getOrThrowWith(
    Schema.decodeUnknownOption(
      Schema.Struct({
        messages: Schema.Array(TdMessage),
        next: Schema.optional(Schema.String),
      }),
    )(value),
    failed,
  )
  return { lines: page.messages.map(lineFrom), next: page.next }
}

/** A page of the messages saved from one chat (a Saved Messages topic). */
export const savedTopicMessages = async (
  id: string,
  topic: string,
  from: string | undefined,
): Promise<{ lines: Array<ChatLine>; next: string | undefined }> => {
  const value = await accountCall(id, 'saved_topic_messages', {
    topic,
    ...(from === undefined ? {} : { from }),
  })
  const page = Option.getOrThrowWith(
    Schema.decodeUnknownOption(
      Schema.Struct({
        messages: Schema.Array(TdMessage),
        next: Schema.optional(Schema.String),
      }),
    )(value),
    failed,
  )
  return { lines: page.messages.map(lineFrom), next: page.next }
}

/** How many messages each shared media tab of a chat has. */
export const sharedCounts = async (
  id: string,
  chatId: string,
  topic: string | undefined,
): Promise<Record<string, number>> => {
  const value = await accountCall(id, 'shared_counts', {
    chatId,
    ...(topic === undefined ? {} : { topic }),
  })
  const counts = Option.getOrThrowWith(
    Schema.decodeUnknownOption(
      Schema.Array(
        Schema.Struct({ kind: Schema.String, count: Schema.Number }),
      ),
    )(value),
    failed,
  )
  return Object.fromEntries(counts.map(({ kind, count }) => [kind, count]))
}

/** The chats Saved Messages has messages from. */
export const savedTopics = async (
  id: string,
): Promise<ReadonlyArray<SavedTopic>> =>
  Option.getOrThrowWith(
    Schema.decodeUnknownOption(Schema.Array(SavedTopic))(
      await accountCall(id, 'saved_topics'),
    ),
    failed,
  )

/** Who or what a chat is: username, phone, bio, members. */
export const chatProfile = async (
  id: string,
  chatId: string,
): Promise<ProfileInfo> =>
  Option.getOrThrowWith(
    Schema.decodeUnknownOption(ProfileInfo)(
      await accountCall(id, 'chat_profile', { chatId }),
    ),
    failed,
  )

/** The stickers of custom emoji, by id; ids Telegram does not know are
 *  left out. */
export const customEmoji = async (
  id: string,
  ids: ReadonlyArray<string>,
): Promise<Array<CustomEmoji>> =>
  Option.getOrElse(
    Schema.decodeUnknownOption(Schema.Array(CustomEmoji))(
      await accountCall(id, 'custom_emoji', { ids }),
    ),
    () => [],
  ).slice()

/**
 * Opens a link outside the page: the Android app's browser, the desktop's
 * (`open_link`), or a new tab. Only web, mail and phone links, and a point
 * for the phone's maps app (`geo:`).
 */
export const openLink = async (url: string): Promise<void> => {
  if (!/^(https?:|mailto:|tel:|geo:)/i.test(url)) {
    return
  }
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  const android: unknown = isRecord(bridge)
    ? Reflect.get(bridge, 'openUrl')
    : undefined
  if (isRecord(bridge) && typeof android === 'function') {
    Reflect.apply(android, bridge, [url])
    return
  }
  const tauri = tauriInvoke()
  if (tauri !== undefined) {
    await tauri('open_link', { url })
    return
  }
  window.open(url, '_blank', 'noopener,noreferrer')
}

/**
 * Tells the account's TDLib that the device's network may have changed: it
 * reopens its connections at once rather than waiting for dead ones to time
 * out (`network_changed` in crates/telegram).
 */
export const networkChanged = async (id: string): Promise<void> => {
  await accountCall(id, 'network_changed')
}

/**
 * The person wants the account connected now, or did what the network asked
 * on its own site (`Connection` 'ActionRequired').
 */
export const tryAgain = async (id: string): Promise<void> => {
  await accountCall(id, 'try_again')
}

/**
 * The person reached the end of the account's chat list, or searches it
 * (`all`): the network reads its older chats now (`listsSlowly`).
 */
export const moreChats = async (id: string, all: boolean): Promise<void> => {
  await accountCall(id, 'more_chats', { all })
}

export const setPinned = async (
  id: string,
  chatId: string,
  pinned: boolean,
  archived: boolean,
): Promise<void> => {
  await accountCall(id, 'set_pinned', { chatId, pinned, archived })
}

export const setArchived = async (
  id: string,
  chatId: string,
  archived: boolean,
): Promise<void> => {
  await accountCall(id, 'set_archived', { chatId, archived })
}

export const setMuted = async (
  id: string,
  chatId: string,
  muted: boolean,
): Promise<void> => {
  await accountCall(id, 'set_muted', { chatId, muted })
}

/**
 * Telegram's "Delete chat": a private or secret chat loses its history
 * (for the other side too with `revoke`) and leaves the list; a group or
 * channel is left.
 */
export const deleteChat = async (
  id: string,
  chatId: string,
  revoke: boolean,
): Promise<void> => {
  await accountCall(id, 'delete_chat', { chatId, revoke })
}

/** Deletes new messages in a chat this many seconds after sending; 0 is off. */
export const setAutoDelete = async (
  id: string,
  chatId: string,
  seconds: number,
): Promise<void> => {
  await accountCall(id, 'set_auto_delete', { chatId, seconds })
}

/** Reads messages, or with none the whole chat, for this account alone. */
export const readPrivately = async (
  id: string,
  chatId: string,
  messageIds: ReadonlyArray<string>,
): Promise<void> => {
  await accountCall(id, 'read_privately', { chatId, messageIds })
}

/** Marks a chat read, or unread as Telegram's "Mark as unread" does. */
export const setChatRead = async (
  id: string,
  chatId: string,
  read: boolean,
): Promise<void> => {
  await accountCall(id, 'set_chat_read', { chatId, read })
}

/** A chat a search found; `global` when only Telegram has it (not joined). */
export type FoundChat = {
  readonly face: StoredFace
  readonly global: boolean
}

/** Chats whose name matches: the account's first, then Telegram's public ones. */
export const searchChats = async (
  id: string,
  query: string,
): Promise<Array<FoundChat>> => {
  const value = await accountCall(id, 'search_chats', { query })
  return Array.isArray(value)
    ? value.flatMap(item =>
        decodeFace(item).map(face => ({
          face,
          global: isRecord(item) && item['global'] === true,
        })),
      )
    : []
}

/** A message a search found, in its chat. */
export type FoundMessage = { readonly chatId: string; readonly line: ChatLine }

/** Messages in every chat that contain the text, newest first. */
export const searchMessages = async (
  id: string,
  query: string,
): Promise<Array<FoundMessage>> => {
  return foundMessages(await accountCall(id, 'search_messages', { query }))
}

/** Messages of several chats, as the client answers them. */
export const foundMessages = (value: unknown): Array<FoundMessage> =>
  Array.isArray(value)
    ? value.flatMap(item =>
        isRecord(item) && typeof item['chatId'] === 'string'
          ? Option.toArray(decodeMessage(item['message'])).map(message => ({
              chatId: String(item['chatId']),
              line: lineFrom(message),
            }))
          : [],
      )
    : []

/** Messages in one chat that contain the text, newest first. */
export const searchChatMessages = async (
  id: string,
  chatId: string,
  query: string,
  // Only this member's (`user:<id>`, `chat:<id>`, or `me`); then no words
  // find every one of theirs.
  sender?: string,
): Promise<Array<TdMessage>> =>
  messagesFrom(
    await accountCall(
      id,
      'search_chat_messages',
      sender === undefined ? { chatId, query } : { chatId, query, sender },
    ),
  )

/** A group's members matching the words, to search one's messages. */
export const chatMembers = async (
  id: string,
  chatId: string,
  query: string,
): Promise<Array<Sender>> => {
  const value = await accountCall(id, 'chat_members', { chatId, query })
  return Array.isArray(value)
    ? value.flatMap(item =>
        Option.toArray(Schema.decodeUnknownOption(Sender)(item)),
      )
    : []
}

/** A message's details (crates/telegram's `details.rs`); fails for one Telegram deleted. */
export const messageDetails = async (
  id: string,
  chatId: string,
  messageId: string,
): Promise<MessageDetails> =>
  Option.getOrThrowWith(
    Schema.decodeUnknownOption(MessageDetails)(
      await accountCall(id, 'message_details', { chatId, messageId }),
    ),
    failed,
  )

/** A chat's messages Telegram deleted that this client kept, newest first. */
export const deletedMessages = async (
  id: string,
  chatId: string,
): Promise<Array<TdMessage>> =>
  messagesFrom(await accountCall(id, 'deleted_messages', { chatId }))

/** Forgets a chat's kept deleted messages and their files. */
export const clearDeleted = async (
  id: string,
  chatId: string,
): Promise<void> => {
  await accountCall(id, 'clear_deleted', { chatId })
}

/** The history around a message, oldest first. */
export const loadAround = async (
  id: string,
  chatId: string,
  messageId: string,
): Promise<Array<TdMessage>> =>
  messagesFrom(await accountCall(id, 'messages_around', { chatId, messageId }))

/** A page of messages newer than `after`; empty at the newest. */
export const loadNewer = async (
  id: string,
  chatId: string,
  after: string,
): Promise<Array<TdMessage>> =>
  messagesFrom(await accountCall(id, 'messages_after', { chatId, after }))

/** Where a tap on "Forwarded from" goes (crates/telegram's `ForwardTarget`). */
export const ForwardTarget = UiSchema.TaggedEnum({
  // The chat, on the history around the message.
  Message: { face: StoredFace, messageId: Schema.String },
  // The chat at its newest: a user's chat, or the message is gone.
  Chat: { face: StoredFace },
  // Nothing to open, and why.
  Notice: { reason: Schema.String },
})
export type ForwardTarget = typeof ForwardTarget.Type

/** The client's answer; `chat` is a list row, as a search's chats are. */
const TdForwardTarget = Schema.Union([
  Schema.TaggedStruct('Message', {
    chat: Schema.Unknown,
    messageId: Schema.String,
  }),
  Schema.TaggedStruct('Chat', { chat: Schema.Unknown }),
  Schema.TaggedStruct('Notice', { reason: Schema.String }),
])

/**
 * Where a forward's "Forwarded from" goes: the original message (or the
 * one a Saved Messages copy came from), else the sender's chat, else why
 * neither can open.
 */
export const forwardTarget = async (
  id: string,
  forward: ForwardInfo,
): Promise<ForwardTarget> => {
  const target = Option.getOrThrowWith(
    Schema.decodeUnknownOption(TdForwardTarget)(
      await accountCall(id, 'forward_target', { forward }),
    ),
    failed,
  )
  if (target._tag === 'Notice') {
    return ForwardTarget.Notice({ reason: target.reason })
  }
  const face = decodeFace(target.chat)[0]
  if (face === undefined) {
    throw failed()
  }
  return target._tag === 'Message'
    ? ForwardTarget.Message({ face, messageId: target.messageId })
    : ForwardTarget.Chat({ face })
}

/** A sticker Telegram has: its file, a still, its emoji and pack. */
export const StickerItem = Schema.Struct({
  fileId: Schema.Number,
  thumbFileId: Schema.optional(Schema.Number),
  emoji: Schema.String,
  // What its network calls it, to search by.
  name: Schema.optional(Schema.String),
  mime: Schema.String,
  width: Schema.Number,
  height: Schema.Number,
  setId: Schema.String,
})
export type StickerItem = typeof StickerItem.Type

/** A sticker pack; `stickers` is empty in the installed list. */
export const StickerPack = Schema.Struct({
  id: Schema.String,
  title: Schema.String,
  name: Schema.String,
  installed: Schema.Boolean,
  archived: Schema.Boolean,
  official: Schema.Boolean,
  count: Schema.Number,
  cover: Schema.optional(StickerItem),
  stickers: Schema.Array(StickerItem),
})
export type StickerPack = typeof StickerPack.Type

const decodePacks = Schema.decodeUnknownOption(Schema.Array(StickerPack))
const decodeStickers = Schema.decodeUnknownOption(Schema.Array(StickerItem))

/** The account's installed sticker packs. */
export const stickerPacks = async (
  id: string,
): Promise<ReadonlyArray<StickerPack>> =>
  Option.getOrElse(
    decodePacks(await accountCall(id, 'sticker_packs')),
    () => [],
  )

/** One pack with all its stickers. */
export const stickerPack = async (
  id: string,
  setId: string,
): Promise<StickerPack> =>
  Option.getOrThrowWith(
    Schema.decodeUnknownOption(StickerPack)(
      await accountCall(id, 'sticker_pack', { setId }),
    ),
    failed,
  )

/** Stickers the account sent lately. */
export const recentStickers = async (
  id: string,
): Promise<ReadonlyArray<StickerItem>> =>
  Option.getOrElse(
    decodeStickers(await accountCall(id, 'recent_stickers')),
    () => [],
  )

/** Adds a pack to the account's stickers, or removes it. */
export const setStickerPackInstalled = async (
  id: string,
  setId: string,
  installed: boolean,
): Promise<void> => {
  await accountCall(id, 'set_sticker_pack_installed', { setId, installed })
}

/** A still the page already made (a round video's), as an upload's. */
const stillOf = async (still: Blob, side: number) => {
  const shown = Math.min(side, STILL_SIDE)
  return { data: await readBase64(still), width: shown, height: shown }
}

/** A video's still as an upload carries it. */
const uploadStill = async (still: Still | undefined) =>
  still === undefined
    ? undefined
    : {
        data: await readBase64(still.blob),
        width: still.width,
        height: still.height,
      }

/**
 * How a picked file is sent, by its type, as Telegram does: images as
 * photos, GIFs as animations, videos as videos, audio as audio files, and
 * anything else (an SVG, a PDF, an archive) as a file.
 */
export const kindForFile = (file: File): MediaKind => {
  if (file.type === 'image/gif') {
    return 'animation'
  }
  if (file.type.startsWith('video/')) {
    return 'video'
  }
  if (file.type.startsWith('image/') && file.type !== 'image/svg+xml') {
    return 'photo'
  }
  return musicType(file) === '' ? 'document' : 'audio'
}

// Telegram clients send 100 samples for a voice note's waveform.
const WAVEFORM_SAMPLES = 100

/** Packs 0–31 samples into Telegram's 5-bit waveform, base64. */
export const packWaveform = (samples: ReadonlyArray<number>): string => {
  const bytes = new Uint8Array(Math.ceil((samples.length * 5) / 8))
  samples.forEach((sample, index) => {
    const bit = index * 5
    const value = Math.max(0, Math.min(31, Math.round(sample))) << (bit % 8)
    bytes[bit >> 3] = (bytes[bit >> 3] ?? 0) | (value & 0xff)
    if ((bit >> 3) + 1 < bytes.length) {
      bytes[(bit >> 3) + 1] = (bytes[(bit >> 3) + 1] ?? 0) | (value >> 8)
    }
  })
  return btoa(String.fromCharCode(...bytes))
}

/**
 * A voice note's waveform, as other Telegram clients draw it: the peak
 * loudness of 100 slices, scaled so the loudest is 31. '' when the browser
 * cannot decode the file.
 */
const voiceWaveform = async (file: File): Promise<string> => {
  try {
    const context = new OfflineAudioContext(1, 1, 48_000)
    const audio = await context.decodeAudioData(await file.arrayBuffer())
    const channel = audio.getChannelData(0)
    const slice = Math.max(1, Math.floor(channel.length / WAVEFORM_SAMPLES))
    const peaks = Array.from({ length: WAVEFORM_SAMPLES }, (_, index) => {
      let peak = 0
      const end = Math.min(channel.length, (index + 1) * slice)
      for (let at = index * slice; at < end; at += 1) {
        peak = Math.max(peak, Math.abs(channel[at] ?? 0))
      }
      return peak
    })
    const loudest = Math.max(...peaks, 1e-6)
    return packWaveform(peaks.map(peak => (peak / loudest) * 31))
  } catch {
    return ''
  }
}

/** What a music file's tags say, as an upload carries it: Telegram shows
 *  the title and artist, with the cover. */
const songOf = async (file: File) => {
  const { title, artist, cover, tagged } = await readTags(file, file.name)
  const small =
    cover === undefined ? undefined : await smallCover(cover, STILL_SIDE)
  return {
    // Without tags the file's own name shows, as Telegram's apps show it.
    ...(tagged ? { title, performer: artist } : {}),
    ...(small === undefined
      ? {}
      : {
          thumbnail: {
            data: await readBase64(small.blob),
            width: small.width,
            height: small.height,
          },
        }),
  }
}

// A video's still and length. In the Linux app a big file fails to open every
// few times (mediaOpening.ts), each time after seconds on a slow machine, and
// without them the video goes out as an empty box of 0:00.
const STILL_WAIT_MS = onWebKitGtk() ? 40_000 : 10_000

/** What the page already knows about a file: a recording's length and
 *  waveform (0–31 samples); a round video's side and still. */
export type Known = {
  readonly duration?: number | undefined
  readonly waveform?: ReadonlyArray<number> | undefined
  readonly side?: number | undefined
  readonly still?: Blob | undefined
  /** Covered until a tap; seconds it lasts once opened (sendHow.ts). */
  readonly covered?: boolean | undefined
  readonly timer?: number | undefined
  /** Files picked together: they go out in this order, one after another. */
  readonly batch?: string | undefined
  readonly options?: SendOptions | undefined
}

/**
 * A picked file as crates/telegram's `Upload`: its bytes streamed to a part
 * beforehand (`streamFile` in upload.ts), which the upload names.
 */
const upload = async (
  id: string,
  kind: MediaKind,
  picked: File,
  caption: string,
  replyTo: string | undefined,
  known: Known = {},
) => {
  // A music file may come without its media type.
  const file =
    kind === 'audio' && picked.type !== musicType(picked)
      ? new File([picked], picked.name, { type: musicType(picked) })
      : picked
  const facts = factsOf(picked)
  const start = performance.now()
  // How long each step took, for the timing log.
  const steps: Array<string> = []
  const step = <A>(name: string, work: Promise<A>): Promise<A> =>
    work.then(result => {
      steps.push(`${name} ${since(start)} ms`)
      return result
    })
  diag(`send ${kind}: preparing ${file.size} bytes`)
  const streamed = streamFile(
    accountInvoke(id),
    id,
    file,
    PIECE_BYTES,
    rawPiece(id),
  )
  // The message waits for the bytes anyway, and handing over a big file
  // keeps the page busy: what is read from it has its seconds after that.
  const within = <A>(ms: number, work: Promise<A>, fallback: A) =>
    withinAfter(streamed, ms, work, fallback)
  const [part, size, waveform, thumbnail, song] = await Promise.all([
    step('stream', streamed),
    known.duration === undefined
      ? step(
          'measure',
          within(
            // Its still is waited for anyway.
            file.type.startsWith('video/') ? STILL_WAIT_MS : 3_000,
            facts.size,
            NO_SIZE,
          ),
        )
      : Promise.resolve({
          width: known.side ?? 0,
          height: known.side ?? 0,
          duration: Math.round(known.duration),
        }),
    kind !== 'voice'
      ? Promise.resolve('')
      : known.waveform !== undefined && known.waveform.length > 0
        ? Promise.resolve(packWaveform(known.waveform))
        : step('waveform', within(3_000, voiceWaveform(file), '')),
    known.still !== undefined && known.side !== undefined
      ? stillOf(known.still, known.side)
      : (kind === 'video' || kind === 'videoNote' || kind === 'animation') &&
          file.type.startsWith('video/')
        ? step(
            'still',
            within(STILL_WAIT_MS, facts.still.then(uploadStill), undefined),
          )
        : Promise.resolve(undefined),
    kind === 'audio'
      ? step('tags', within(5_000, songOf(file), {}))
      : Promise.resolve({}),
  ])
  diag(`send ${kind}: prepared in ${since(start)} ms (${steps.join(', ')})`)
  return {
    kind,
    name: file.name,
    part,
    caption,
    ...size,
    ...howFields(known),
    ...(waveform === '' ? {} : { waveform }),
    ...(thumbnail === undefined ? {} : { thumbnail }),
    ...song,
    ...(replyTo === undefined ? {} : { replyTo }),
    ...(known.options === undefined
      ? {}
      : { options: sendOptionsArg(known.options) }),
  }
}

type Prepared = Awaited<ReturnType<typeof upload>>

/** Sends a file as one of the eight media kinds, with an optional caption. */
export const sendMedia = async (
  id: string,
  chatId: string,
  kind: MediaKind,
  file: File,
  caption: string,
  replyTo?: string,
  known?: Known,
): Promise<TdMessage> => {
  const start = performance.now()
  const sent = await inOrder(
    known?.batch,
    upload(id, kind, file, caption, replyTo, known),
    prepared => accountCall(id, 'send_media', { chatId, upload: prepared }),
  )
  diag(`send ${kind}: the client answered in ${since(start)} ms`)
  return messageOrFail(sent)
}

/** A picked photo or video as one call carries it, for a story. */
export const storyUpload = async (id: string, file: File) =>
  upload(
    id,
    file.type.startsWith('video/') ? 'video' : 'photo',
    file,
    '',
    undefined,
  )

/** A picked picture as one call carries it, for a poll. */
const pictureUpload = async (id: string, file: File) =>
  upload(id, 'photo', file, '', undefined)

/**
 * Puts another file in a sent message, keeping its words. A photo's place
 * is taken by a photo or video, a file's by a file.
 */
export const replaceMedia = async (
  id: string,
  chatId: string,
  before: ChatLine,
  file: File,
): Promise<TdMessage> =>
  messageOrFail(
    await accountCall(id, 'replace_media', {
      chatId,
      messageId: before.id ?? '',
      upload: await upload(
        id,
        before.media?.kind === 'document' ? 'document' : kindForFile(file),
        file,
        before.media?.caption ?? before.text,
        undefined,
      ),
    }),
  )

/**
 * Sends photos and videos together as one album, as Telegram groups them;
 * the caption goes on the first. Resolves to the messages as queued.
 */
export const sendAlbum = async (
  id: string,
  chatId: string,
  files: ReadonlyArray<File>,
  caption: string,
  replyTo?: string,
  known: Pick<Known, 'batch' | 'covered' | 'options'> = {},
): Promise<Array<TdMessage>> =>
  messagesFrom(
    await inOrder(
      known.batch,
      albumOf(id, files, caption, replyTo, known),
      uploads => accountCall(id, 'send_album', { chatId, uploads }),
    ),
  )

/** An album's files as uploads; none are left behind when one fails. */
const albumOf = async (
  id: string,
  files: ReadonlyArray<File>,
  caption: string,
  replyTo: string | undefined,
  known: Known,
): Promise<ReadonlyArray<Prepared>> => {
  const settled = await Promise.allSettled(
    files.map((file, index) =>
      upload(
        id,
        kindForFile(file),
        file,
        index === 0 ? caption : '',
        replyTo,
        known,
      ),
    ),
  )
  const uploads = settled.flatMap(result =>
    result.status === 'fulfilled' ? [result.value] : [],
  )
  const refused = settled.find(result => result.status === 'rejected')
  if (refused !== undefined) {
    // The other files' parts will not be sent.
    await Promise.all(
      uploads.map(({ part }) => dropPart(accountInvoke(id), id, part)),
    )
    throw refused.reason
  }
  return uploads
}

// In the browser TDLib's files live in the Origin Private File System, which
// the wasm module mounts at this path (crates/telegram-web).
const OPFS_MOUNT = '/tdlib/'

/**
 * A file TDLib keeps in OPFS, opened by the page itself: the browser reads
 * it from disk when it is used, so nothing is copied and any size works.
 */
const opfsFile = async (path: string, mime: string): Promise<Blob> => {
  if (!path.startsWith(OPFS_MOUNT)) {
    throw failed()
  }
  const parts = path
    .slice(OPFS_MOUNT.length)
    .split('/')
    .filter(part => part !== '')
  const name = parts.pop()
  if (name === undefined) {
    throw failed()
  }
  let directory = await navigator.storage.getDirectory()
  for (const part of parts) {
    directory = await directory.getDirectoryHandle(part)
  }
  const file = await (await directory.getFileHandle(name)).getFile()
  // A slice with the media type, still backed by the file on disk.
  return file.slice(0, file.size, mime)
}

/**
 * A file at the desktop or Android app's `tdfile:` protocol
 * (desktop/src/files.rs), which serves TDLib's copy on disk a range at a
 * time; undefined outside those apps.
 */
const appFileUrl = (
  id: string,
  fileId: number,
  mime: string,
): string | undefined => {
  const file = `${id}/${fileId}/${mime}`
  const internals: unknown = Reflect.get(globalThis, '__TAURI_INTERNALS__')
  const convert: unknown = isRecord(internals)
    ? Reflect.get(internals, 'convertFileSrc')
    : undefined
  return typeof convert === 'function'
    ? String(Reflect.apply(convert, internals, [file, 'tdfile']))
    : undefined
}

/**
 * Where the Linux app's page plays a video or audio file from: the app's own
 * server on this computer (desktop/src/media_server.rs). Its web view plays
 * nothing from `tdfile:`, and an object URL past 2 MiB only now and then.
 * Undefined in the other shells, and for a small file.
 */
const servedMediaUrl = async (
  id: string,
  fileId: number,
  mime: string,
): Promise<string | undefined> => {
  const tauri = tauriInvoke()
  if (tauri === undefined || !/^(audio|video)\//.test(mime)) {
    return undefined
  }
  // What went wrong with the file, its bytes say below (`fileBytesUrl`).
  const base = await tauri('media_server', { id, fileId }).catch(
    () => undefined,
  )
  return typeof base === 'string'
    ? `${base}/${encodeURIComponent(`${id}/${fileId}/${mime}`)}`
    : undefined
}

/** A piece of a file as it downloads, for the website's player. */
const filePiece: GetPiece = async (id, fileId, offset, length) => {
  const piece = await accountCall(id, 'file_piece', { fileId, offset, length })
  const data = isRecord(piece) ? piece['data'] : undefined
  const total = isRecord(piece) ? piece['total'] : undefined
  if (typeof data !== 'string' || typeof total !== 'number') {
    throw failed()
  }
  const bytes = Uint8Array.from(atob(data), char => char.charCodeAt(0))
  return { bytes: bytes.buffer, total }
}

/**
 * Where a video plays from while it downloads, on the networks with
 * `streaming`: the Linux app's own server (desktop/src/media_stream.rs), the
 * Android app's `tdfile:` protocol (files.rs), the website's media worker
 * (webStream.ts). The whole file's address where none of them can.
 */
export const playableUrl = async (
  id: string,
  fileId: number,
  mime: string,
): Promise<string> => {
  const base = await tauriInvoke()?.('media_stream', { id }).catch(
    () => undefined,
  )
  return typeof base === 'string'
    ? `${base}/${encodeURIComponent(`${id}/${fileId}/${mime}`)}`
    : ((tauriInvoke() === undefined
        ? await webStreamUrl(id, fileId, mime, filePiece)
        : undefined) ?? fileUrl(id, fileId, mime))
}

/**
 * The address to save a file from: a video that plays while it downloads
 * is saved whole.
 */
export const savableUrl = async (url: string): Promise<string> => {
  const file = fileOfStream(url)
  return file === undefined
    ? url
    : fileBytesUrl(file.account, file.fileId, file.mime)
}

/** Whether the network gives a piece of a file now. */
export const givesPieces = (id: string, fileId: number): Promise<boolean> =>
  filePiece(id, fileId, 0, 1).then(
    () => true,
    () => false,
  )

/**
 * A file's first bytes: a piece of it where the network gives one, else of
 * the client's copy, downloaded first.
 */
export const fileHead = async (
  id: string,
  fileId: number,
  mime: string,
): Promise<Uint8Array> => {
  try {
    return new Uint8Array((await filePiece(id, fileId, 0, HEAD_BYTES)).bytes)
  } catch {
    // Below: from the whole file.
  }
  const tauri = tauriInvoke()
  if (tauri !== undefined) {
    const head = await tauri('file_head', { id, fileId })
    if (typeof head !== 'string') {
      throw failed()
    }
    return Uint8Array.from(atob(head), char => char.charCodeAt(0))
  }
  const url = await fileBytesUrl(id, fileId, mime)
  try {
    const blob = await (await fetch(url)).blob()
    return new Uint8Array(await blob.slice(0, HEAD_BYTES).arrayBuffer())
  } finally {
    URL.revokeObjectURL(url)
  }
}

// The object URLs made of files' bytes here, each for one file.
const madeUrls = new Set<string>()

const madeUrl = (blob: Blob): string => {
  const url = URL.createObjectURL(blob)
  madeUrls.add(url)
  return url
}

/** Lets go of a file's address that nothing shows any more, if it was made
 *  here: its bytes stay in memory for as long as it stands. */
export const releaseUrl = (url: string): void => {
  if (madeUrls.delete(url)) {
    URL.revokeObjectURL(url)
  }
}

/**
 * A picture's address at the app's own copy on the disk, where there is an
 * app: nothing of it is kept in the page's memory.
 */
export const diskUrl = async (
  id: string,
  fileId: number,
  mime: string,
): Promise<string> => {
  const url = appFileUrl(id, fileId, mime)
  if (url === undefined) {
    return fileUrl(id, fileId, mime)
  }
  // Downloaded first, so that what fails says why.
  await accountCall(id, 'file_path', { fileId })
  return url
}

/** An address the page can show or play a file from. */
export const fileUrl = async (
  id: string,
  fileId: number,
  mime: string,
): Promise<string> =>
  (await servedMediaUrl(id, fileId, mime)) ?? fileBytesUrl(id, fileId, mime)

/** A file's bytes as an object URL, which the page can also read. */
export const fileBytesUrl = async (
  id: string,
  fileId: number,
  mime: string,
): Promise<string> => {
  if (tauriInvoke() === undefined && 'storage' in navigator) {
    try {
      const path = await accountCall(id, 'file_path', { fileId })
      if (typeof path === 'string') {
        return madeUrl(await opfsFile(path, mime))
      }
    } catch {
      // Below: the bytes through the client, up to its size limit.
    }
  }
  let value: unknown
  try {
    value = await accountCall(id, 'file', { fileId })
  } catch (error) {
    // Past the client's byte limit the desktop and Android apps play the
    // file from the client's copy instead, never holding it in the page.
    // The app finds the account's network itself (`file_on_disk`), so this
    // is for every network's files.
    const big = String(error).includes('FILE_TOO_LARGE')
      ? appFileUrl(id, fileId, mime)
      : undefined
    if (big === undefined) {
      throw error
    }
    return big
  }
  if (typeof value !== 'string') {
    throw failed()
  }
  const binary = atob(value)
  const bytes = new Uint8Array(binary.length)
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index)
  }
  return madeUrl(new Blob([bytes], { type: mime }))
}

// The Android app's answer to a save (MainActivity.kt's `saveLater`).
const SAVED_EVENT = 'crm:saved'
let saveTickets = 0

/** The Android app's bridge (MainActivity.kt), when the page runs there. */
const androidBridge = ():
  | {
      readonly save: (
        path: string,
        name: string,
        mime: string,
      ) => Promise<string>
    }
  | undefined => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  if (!isRecord(bridge)) {
    return undefined
  }
  const saveLater: unknown = Reflect.get(bridge, 'saveLater')
  if (typeof saveLater !== 'function') {
    return undefined
  }
  // The app copies the file on a thread of its own (a big one would hold
  // up the page), then answers with a `crm:saved` event for this ticket:
  // where it went, or "" when it could not.
  return {
    save: (path, name, mime) =>
      new Promise<string>(resolve => {
        saveTickets += 1
        const ticket = String(saveTickets)
        const answered = (event: Event) => {
          const detail: unknown =
            event instanceof CustomEvent ? event.detail : undefined
          if (!isRecord(detail) || detail['ticket'] !== ticket) {
            return
          }
          document.removeEventListener(SAVED_EVENT, answered)
          const where = detail['where']
          resolve(typeof where === 'string' ? where : '')
        }
        document.addEventListener(SAVED_EVENT, answered)
        Reflect.apply(saveLater, bridge, [path, name, mime, ticket])
      }),
  }
}

// The Android app's word of a file it makes playable (MediaConvert.kt).
const MADE_EVENT = 'crm:made'
let makeTickets = 0

const madeBridge = () => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  const call = (name: string): unknown =>
    isRecord(bridge) ? Reflect.get(bridge, name) : undefined
  const make = call('makePlayable')
  const stop = call('stopMaking')
  return typeof make === 'function' && typeof stop === 'function'
    ? {
        make: (path: string, ticket: string) =>
          Reflect.apply(make, bridge, [path, ticket]),
        stop: () => Reflect.apply(stop, bridge, []),
      }
    : undefined
}

/** Whether the app can make a file its web view has no player for into one
 *  it plays: on Android, with the phone's own decoders. The Linux app's web
 *  view plays them as they are. */
export const makesPlayable = (): boolean => madeBridge() !== undefined

/** Resolves to where the file made of one can be played from; '' if the app
 *  could not. One at a time: another ends the one before. */
export const makePlayable = async (
  id: string,
  fileId: number,
  report: (percent: number) => void,
): Promise<string> => {
  const bridge = madeBridge()
  const path = await accountCall(id, 'file_path', { fileId })
  if (bridge === undefined || typeof path !== 'string') {
    return ''
  }
  return new Promise<string>(resolve => {
    makeTickets += 1
    const ticket = String(makeTickets)
    const told = (event: Event) => {
      const detail: unknown =
        event instanceof CustomEvent ? event.detail : undefined
      if (!isRecord(detail) || detail['ticket'] !== ticket) {
        return
      }
      const name = detail['name']
      if (typeof name !== 'string') {
        report(Number(detail['percent']))
        return
      }
      document.removeEventListener(MADE_EVENT, told)
      resolve(name === '' ? '' : `http://tdfile.localhost/made/${name}`)
    }
    document.addEventListener(MADE_EVENT, told)
    bridge.make(path, ticket)
  })
}

export const stopMaking = (): void => {
  madeBridge()?.stop()
}

// The Android app's word of a file it handed to another app.
const OPENED_EVENT = 'crm:opened'
let openTickets = 0

const openLater = ():
  | ((...args: ReadonlyArray<string>) => void)
  | undefined => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  const open: unknown = isRecord(bridge)
    ? Reflect.get(bridge, 'openLater')
    : undefined
  return typeof open === 'function'
    ? (...args) => {
        Reflect.apply(open, bridge, args)
      }
    : undefined
}

/** Whether a file can be handed to another app: not from a browser's page. */
export const opensElsewhere = (): boolean =>
  openLater() !== undefined ||
  (tauriInvoke() !== undefined && androidBridge() === undefined)

/** Opens a sound or video in the device's own app for it. Fails without one. */
export const openElsewhere = async (
  id: string,
  fileId: number,
  name: string,
  mime: string,
): Promise<void> => {
  const open = openLater()
  if (open === undefined) {
    const tauri = tauriInvoke()
    if (tauri === undefined) {
      throw failed()
    }
    await tauri('open_file', { id, fileId })
    return
  }
  const path = await accountCall(id, 'file_path', { fileId })
  if (typeof path !== 'string') {
    throw failed()
  }
  const opened = await new Promise<boolean>(resolve => {
    openTickets += 1
    const ticket = String(openTickets)
    const told = (event: Event) => {
      const detail: unknown =
        event instanceof CustomEvent ? event.detail : undefined
      if (isRecord(detail) && detail['ticket'] === ticket) {
        document.removeEventListener(OPENED_EVENT, told)
        resolve(detail['opened'] === true)
      }
    }
    document.addEventListener(OPENED_EVENT, told)
    open(path, name, mime, ticket)
  })
  if (!opened) {
    throw failed()
  }
}

/** Whether files are saved by the shell itself (the Android app). */
export const savesNatively = (): boolean =>
  androidBridge() !== undefined || tauriInvoke() !== undefined

/**
 * Saves a Telegram file to the device's Downloads, whatever its size, as
 * Telegram Desktop does: the shell copies TDLib's file on disk there, so
 * its bytes never pass through the page. The Android app's bridge does it
 * on Android (a WebView ignores a page's own download links), the
 * `telegram_save_file` command in the desktop app. Resolves to where it
 * went ("Download/name", "Downloads/name").
 */
export const saveToDevice = async (
  id: string,
  fileId: number,
  name: string,
  mime: string,
): Promise<string> => {
  const bridge = androidBridge()
  if (bridge === undefined) {
    const tauri = tauriInvoke()
    if (tauri === undefined) {
      throw failed()
    }
    const saved = await tauri(commandFor(id, 'save_file'), { id, fileId, name })
    if (typeof saved !== 'string') {
      throw failed()
    }
    return saved
  }
  const path = await accountCall(id, 'file_path', { fileId })
  if (typeof path !== 'string') {
    throw failed()
  }
  const saved = await bridge.save(path, name, mime)
  if (saved === '') {
    throw new Error(t('Could not save the file.'))
  }
  return saved
}

/**
 * Saves words of the app's own as a file: in the apps to Downloads, as any
 * file goes there (the shell writes it, `save_text`), in a browser as a
 * download. Resolves to where it went.
 */
export const saveText = async (
  text: string,
  name: string,
  mime: string,
): Promise<string> => {
  const tauri = tauriInvoke()
  if (tauri === undefined) {
    const url = URL.createObjectURL(new Blob([text], { type: mime }))
    const link = document.createElement('a')
    link.href = url
    link.download = name
    link.click()
    setTimeout(() => URL.revokeObjectURL(url), 10_000)
    return name
  }
  const written = await tauri('save_text', { text, name })
  if (typeof written !== 'string') {
    throw failed()
  }
  const bridge = androidBridge()
  if (bridge === undefined) {
    return written
  }
  // On Android the shell wrote it for the app alone: Kotlin copies it.
  const saved = await bridge.save(written, name, mime)
  await tauri('save_text', { text: null, name })
  if (saved === '') {
    throw new Error(t('Could not save the file.'))
  }
  return saved
}

const decodePresence = Schema.decodeUnknownOption(Presence)

/** Last seen for a private chat's user. */
/** Saved Messages, the chat with oneself; Telegram has it for every account. */
export const savedMessages = async (id: string): Promise<Chat> =>
  Option.getOrThrowWith(
    Schema.decodeUnknownOption(ChatSchema)(
      await accountCall(id, 'saved_messages'),
    ),
    failed,
  )

export const loadPresence = async (
  id: string,
  chatId: string,
): Promise<Presence> =>
  Option.getOrElse(
    decodePresence(await accountCall(id, 'presence', { chatId })),
    () => Presence.Hidden(),
  )

/** Saves this client's copy of a message's secret media. */
export const keepSecret = async (
  id: string,
  chatId: string,
  messageId: string,
): Promise<TdMessage> =>
  messageOrFail(await accountCall(id, 'keep', { chatId, messageId }))

/**
 * Which of `urls` have a play or download button (desktop/src/linkmedia.rs):
 * each one's site, or 'none'. From the URLs alone; only the apps answer,
 * and the browser shows previews only.
 */
export const linkSites = async (
  urls: ReadonlyArray<string>,
): Promise<ReadonlyArray<LinkAnswer>> => {
  const tauri = tauriInvoke()
  if (tauri === undefined) {
    return urls.map(() => 'none')
  }
  const value = await tauri('link_media_sites', { urls })
  const sites = Array.isArray(value) ? value : []
  return urls.map((_, index) =>
    Option.getOrElse(
      Schema.decodeUnknownOption(LinkSite)(sites[index]),
      (): LinkAnswer => 'none',
    ),
  )
}

/**
 * Downloads a message's link and keeps it with the message (the person
 * pressed play or download). Resolves to the message with `linkMedia`.
 */
export const downloadLinkMedia = async (
  id: string,
  chatId: string,
  messageId: string,
  url: string,
  // The id its progress comes under, as a file's (`Progress`).
  progressId: number,
): Promise<TdMessage> =>
  messageOrFail(
    await accountCall(id, 'link_media', {
      chatId,
      messageId,
      url,
      progressId,
    }),
  )

/**
 * Opens secret media, which starts its self-destruct timer in Telegram.
 * Resolves to the kept message with the running timer.
 */
export const openSecret = async (
  id: string,
  chatId: string,
  messageId: string,
): Promise<TdMessage> =>
  messageOrFail(await accountCall(id, 'open_secret', { chatId, messageId }))

/** Sends again messages Telegram refused. */
export const resendMessages = async (
  id: string,
  chatId: string,
  messageIds: ReadonlyArray<string>,
): Promise<void> => {
  await accountCall(id, 'resend', { chatId, messageIds })
}

/** Deletes messages: for everyone with `revoke`, else only for this account. */
export const deleteMessages = async (
  id: string,
  chatId: string,
  messageIds: ReadonlyArray<string>,
  revoke = true,
): Promise<void> => {
  await accountCall(id, 'delete_messages', { chatId, messageIds, revoke })
}

/** Marks messages in a chat read. */
export const markRead = async (
  id: string,
  chatId: string,
  messageIds: ReadonlyArray<string>,
): Promise<void> => {
  const network = networkOf(id)
  // Telegram reads all the time and shows its own count; the other
  // networks' reads go in the phone's log (a count, no ids), as do their
  // failures, which the page would otherwise swallow.
  if (network !== 'telegram') {
    diag(`${network}: mark read asked with ${messageIds.length} ids`)
  }
  try {
    await accountCall(id, 'mark_read', { chatId, messageIds })
  } catch (error) {
    if (network !== 'telegram') {
      diag(`${network}: mark read failed: ${withoutIds(error)}`)
    }
    throw error
  }
}

/** An error's text for the log: digits masked (ids), at most 120 chars. */
const withoutIds = (error: unknown): string =>
  (error instanceof Error ? error.message : String(error))
    .replace(/\d/g, '#')
    .slice(0, 120)

const decodeBackfill = Schema.decodeUnknownOption(BackfillStatus)

const liveEvent = (value: unknown): Array<LiveEvent> => {
  if (!isRecord(value) || typeof value['_tag'] !== 'string') {
    return []
  }
  const chatId = value['chatId']
  switch (value['_tag']) {
    case 'Message':
      return typeof chatId === 'string'
        ? Option.toArray(decodeMessage(value['message'])).map(message =>
            LiveEvent.NewLine({ chatId, line: lineFrom(message) }),
          )
        : []
    case 'SendFailed':
      return typeof chatId === 'string' && typeof value['oldId'] === 'string'
        ? Option.toArray(decodeMessage(value['message'])).map(message =>
            LiveEvent.SendFailed({
              chatId,
              oldId: String(value['oldId']),
              line: lineFrom(message),
            }),
          )
        : []
    case 'Sent':
      return typeof chatId === 'string' && typeof value['oldId'] === 'string'
        ? Option.toArray(decodeMessage(value['message'])).map(message =>
            LiveEvent.Sent({
              chatId,
              oldId: String(value['oldId']),
              line: lineFrom(message),
            }),
          )
        : []
    case 'Edited': {
      const media = Option.getOrUndefined(
        Schema.decodeUnknownOption(Media)(value['media']),
      )
      // The new text's formatting and custom emoji.
      const entities = Option.getOrElse(
        Schema.decodeUnknownOption(Schema.Array(Entity))(value['entities']),
        () => [],
      )
      return typeof chatId === 'string' &&
        typeof value['messageId'] === 'string' &&
        typeof value['text'] === 'string'
        ? [
            LiveEvent.Edited({
              chatId,
              messageId: value['messageId'],
              text: media === undefined ? value['text'] : media.caption,
              ...(entities.length === 0 ? {} : { entities }),
              ...(media === undefined ? {} : { media }),
              // A poll's new counts (polls.rs).
              ...Option.match(Schema.decodeUnknownOption(Poll)(value['poll']), {
                onNone: () => ({}),
                onSome: poll => ({ poll }),
              }),
              ...Option.match(
                Schema.decodeUnknownOption(LinkPreview)(value['linkPreview']),
                {
                  onNone: () => ({}),
                  onSome: linkPreview => ({ linkPreview }),
                },
              ),
            }),
          ]
        : []
    }
    case 'Extras':
      return typeof chatId === 'string' &&
        typeof value['messageId'] === 'string'
        ? [
            LiveEvent.Extras({
              chatId,
              messageId: value['messageId'],
              ...Option.match(
                Schema.decodeUnknownOption(Extras)(value['extras']),
                { onNone: () => ({}), onSome: extras => ({ extras }) },
              ),
            }),
          ]
        : []
    case 'Keyboard':
      return typeof chatId === 'string'
        ? [
            LiveEvent.Keyboard({
              chatId,
              ...Option.match(
                Schema.decodeUnknownOption(ChatKeyboard)(value['keyboard']),
                { onNone: () => ({}), onSome: keyboard => ({ keyboard }) },
              ),
            }),
          ]
        : []
    case 'Location':
      // A live location moved or ended (places.rs).
      return typeof chatId === 'string' &&
        typeof value['messageId'] === 'string'
        ? Option.toArray(
            Schema.decodeUnknownOption(Location)(value['location']),
          ).map(location =>
            LiveEvent.Location({
              chatId,
              messageId: String(value['messageId']),
              location,
            }),
          )
        : []
    case 'Deleted': {
      const ids = value['messageIds']
      const kept = value['kept']
      const expired = value['expired']
      return typeof chatId === 'string' && Array.isArray(ids)
        ? [
            LiveEvent.Deleted({
              chatId,
              messageIds: ids.filter(item => typeof item === 'string'),
              ...(Array.isArray(kept)
                ? { kept: kept.filter(item => typeof item === 'string') }
                : {}),
              ...(Array.isArray(expired)
                ? { expired: expired.filter(item => typeof item === 'string') }
                : {}),
            }),
          ]
        : []
    }
    case 'WasEdited':
      return typeof chatId === 'string' &&
        typeof value['messageId'] === 'string'
        ? [LiveEvent.WasEdited({ chatId, messageId: value['messageId'] })]
        : []
    case 'Headcount':
      return typeof chatId === 'string' && typeof value['online'] === 'number'
        ? [
            LiveEvent.Headcount({
              chatId,
              online: value['online'],
              ...(typeof value['members'] === 'number'
                ? { members: value['members'] }
                : {}),
            }),
          ]
        : []
    case 'Views':
      return typeof chatId === 'string' &&
        typeof value['messageId'] === 'string' &&
        typeof value['views'] === 'number'
        ? [
            LiveEvent.Views({
              chatId,
              messageId: value['messageId'],
              views: value['views'],
            }),
          ]
        : []
    case 'Reactions': {
      const reactions = Schema.decodeUnknownOption(Schema.Array(Reaction))(
        value['reactions'],
      )
      return typeof chatId === 'string' &&
        typeof value['messageId'] === 'string' &&
        Option.isSome(reactions)
        ? [
            LiveEvent.Reactions({
              chatId,
              messageId: value['messageId'],
              reactions: reactions.value,
              ...(typeof value['comments'] === 'number'
                ? { comments: value['comments'] }
                : {}),
            }),
          ]
        : []
    }
    case 'TopicGone':
      return typeof chatId === 'string' && typeof value['topicId'] === 'number'
        ? [LiveEvent.TopicGone({ chatId, topicId: value['topicId'] })]
        : []
    case 'Topic': {
      const info = Schema.decodeUnknownOption(TopicInfo)(value['info'])
      const state = Schema.decodeUnknownOption(TopicState)(value['state'])
      return typeof chatId === 'string' && typeof value['topicId'] === 'number'
        ? [
            LiveEvent.Topic({
              chatId,
              topicId: value['topicId'],
              ...(Option.isSome(info) ? { info: info.value } : {}),
              ...(Option.isSome(state) ? { state: state.value } : {}),
            }),
          ]
        : []
    }
    case 'Connection':
      return Option.toArray(
        Schema.decodeUnknownOption(Connection)(value['state']),
      ).map(state => LiveEvent.Connection({ state }))
    case 'Folders':
      return Option.toArray(
        Schema.decodeUnknownOption(Schema.Array(Folder))(value['folders']),
      ).map(folders => LiveEvent.Folders({ folders }))
    case 'Pinned':
      return typeof chatId === 'string' &&
        typeof value['messageId'] === 'string' &&
        typeof value['pinned'] === 'boolean'
        ? [
            LiveEvent.Pinned({
              chatId,
              messageId: value['messageId'],
              pinned: value['pinned'],
            }),
          ]
        : []
    case 'Reach':
      return Option.toArray(decodeReach(value['reach'])).map(reach =>
        LiveEvent.Reach({ reach }),
      )
    case 'Contacts':
      return [LiveEvent.Contacts()]
    case 'Stories':
      return [LiveEvent.Stories()]
    case 'PersonNote':
      return typeof value['user'] === 'string' &&
        typeof value['text'] === 'string'
        ? [LiveEvent.PersonNote({ user: value['user'], text: value['text'] })]
        : []
    case 'Trouble':
      return typeof value['text'] === 'string'
        ? [
            LiveEvent.Trouble({
              text: value['text'],
              ...(typeof value['page'] === 'string' && {
                page: value['page'],
              }),
            }),
          ]
        : []
    case 'Progress': {
      const { fileId, done, total } = value
      return typeof fileId === 'number' &&
        typeof done === 'number' &&
        typeof total === 'number'
        ? [
            LiveEvent.Progress({
              fileId,
              done,
              total,
              upload: value['upload'] === true,
              complete: value['complete'] === true,
            }),
          ]
        : []
    }
    case 'Opened':
      return typeof chatId === 'string' &&
        typeof value['messageId'] === 'string'
        ? [LiveEvent.Opened({ chatId, messageId: value['messageId'] })]
        : []
    case 'Rules':
      return typeof chatId === 'string' ? [LiveEvent.Rules({ chatId })] : []
    case 'Preview':
      return decodeFace(value['preview']).map(face =>
        LiveEvent.Preview({ face }),
      )
    case 'Status':
      return typeof chatId === 'string'
        ? Option.toArray(decodePresence(value['status'])).map(presence =>
            LiveEvent.Status({ chatId, presence }),
          )
        : []
    // "typing…" and the like (activity.ts).
    case 'Activity':
      return Option.toArray(decodeActivity(value)).map(activity =>
        LiveEvent.Activity(activity),
      )
    case 'HistoryProgress': {
      const { loaded, total, wait } = value
      return typeof chatId === 'string' &&
        typeof loaded === 'number' &&
        typeof total === 'number' &&
        typeof wait === 'number'
        ? [LiveEvent.HistoryProgress({ chatId, loaded, total, wait })]
        : []
    }
    case 'Backfill':
      return Option.toArray(decodeBackfill(value)).map(status =>
        LiveEvent.Backfill(status),
      )
    default:
      return []
  }
}

/**
 * Downloads a chat's whole history to this device and gives its first
 * message's id (undefined for a chat with no messages). How far it got
 * comes as `HistoryProgress` live events. Rejects with "CANCELLED" after
 * `cancelFirstMessage`.
 */
export const firstMessage = async (
  id: string,
  chatId: string,
): Promise<string | undefined> => {
  const value = await accountCall(id, 'first_message', { chatId })
  return typeof value === 'string' ? value : undefined
}

/** Stops a chat's `firstMessage`; what it downloaded stays. */
export const cancelFirstMessage = async (
  id: string,
  chatId: string,
): Promise<void> => {
  await accountCall(id, 'cancel_first_message', { chatId })
}

/**
 * Starts or stops downloading every chat's history in the background; it
 * reports as `Backfill` live events.
 */
export const setBackgroundDownload = async (
  id: string,
  on: boolean,
): Promise<void> => {
  await accountCall(id, 'background_download', { on })
}

/**
 * Real-time updates for an account. Waits up to 25 s for one; call again
 * as soon as it resolves.
 */
export const liveUpdates = async (
  id: string,
  first = false,
): Promise<Array<LiveEvent>> => {
  const value = await accountCall(id, 'updates', { first })
  return Array.isArray(value) ? value.flatMap(liveEvent) : []
}

/** Saves a chat's Telegram draft; blank text clears it. */
export const saveDraft = async (
  id: string,
  chatId: string,
  text: string,
): Promise<void> => {
  await accountCall(id, 'set_draft', { chatId, text })
}

export const restoreAccounts = async (
  apiId: number,
  apiHash: string,
): Promise<Array<Account>> => {
  const value = await invoke('telegram_restore', {
    apiId: String(apiId),
    apiHash,
  })
  return Array.isArray(value) ? value.map(decodeAccount) : []
}

/**
 * The accounts this device keeps on a network other than Telegram, from the
 * shell's `<network>_restore`; none when the shell has no such client.
 */
export const restoreNetwork = async (
  network: Exclude<Network, 'telegram'>,
): Promise<Array<Account>> => {
  const value = await invoke(`${network}_restore`, {})
  return Array.isArray(value) ? value.map(decodeAccount) : []
}

export const ChatSchema = Schema.Struct({
  id: Schema.String,
  title: Schema.String,
  kind: Schema.Literals(['Dialog', 'Group', 'Channel', 'Saved']),
})
export const Account = Schema.Struct({
  id: Schema.String,
  title: Schema.String,
  network: Network,
  chats: Schema.Array(ChatSchema),
  // The network's own id of its user, '' when unknown: two accounts with
  // the same one are one account added twice (duplicates.ts).
  user: Schema.optional(Schema.String),
  // Its user name or phone number, which tells two of one name apart.
  handle: Schema.optional(Schema.String),
  // Where others find it (crates/core's `Reach`).
  reach: Schema.optional(Reach),
  // When it was added here, unix seconds.
  added: Schema.optional(Schema.Number),
})
export type Account = typeof Account.Type

export const AuthResult = UiSchema.TaggedEnum({
  Code: { id: Schema.String },
  // An e-mail address to send the codes to, then the code sent there; the
  // address shows with most of it hidden.
  Email: { id: Schema.String },
  EmailCode: { id: Schema.String, address: Schema.String },
  Password: { id: Schema.String },
  Qr: { id: Schema.String, image: Schema.String },
  // The network's own login page, open in a window of its own (Messenger,
  // Instagram).
  Window: { id: Schema.String },
  // The emoji to pick on the phone (Google Messages), '' until the phone
  // has answered.
  Emoji: { id: Schema.String, emoji: Schema.String },
  // The code to type in the network's app on the phone (WhatsApp).
  PairCode: { id: Schema.String, code: Schema.String },
  Authorized: {
    account: Account,
    faces: Schema.optional(Schema.Array(StoredFace)),
  },
})
export type AuthResult = typeof AuthResult.Type

export const loadAccount = async (id: string): Promise<Account> =>
  decodeAccount(await accountCall(id, 'load_account'))

const decodeActivity = Schema.decodeUnknownOption(ChatActivity)

const isCarriage = Schema.is(Carriage)
const isClosed = Schema.is(Closed)
const isBadge = Schema.is(Badge)
const isSimCard = Schema.is(SimCard)

export const decodeFace = (value: unknown): Array<StoredFace> => {
  if (
    !isRecord(value) ||
    typeof value['id'] !== 'string' ||
    typeof value['text'] !== 'string' ||
    typeof value['date'] !== 'number' ||
    typeof value['unread'] !== 'number'
  ) {
    return []
  }
  const receipt = value['receipt']
  const draft = value['draft']
  const photo = value['photo']
  const mini = value['mini']
  const title = value['title']
  const kind = value['kind']
  const order = value['order']
  const carriage = value['carriage']
  const closed = value['closed']
  const badge = value['badge']
  const one = value['one']
  const sim = value['sim']
  return [
    {
      id: value['id'],
      time: clockTime(value['date']),
      preview: value['text'],
      // Said also when it is not, over what an older row said.
      label: value['label'] === true ? true : undefined,
      serviceLine: value['serviceLine'] === true ? true : undefined,
      shared: value['shared'] === true ? true : undefined,
      unread: value['unread'],
      ...(value['unreadAtLeast'] === true ? { unreadAtLeast: true } : {}),
      receipt:
        receipt === 'sent' || receipt === 'delivered' || receipt === 'read'
          ? receipt
          : 'none',
      lines: [],
      ...(typeof value['by'] === 'string' && value['by'] !== ''
        ? { by: value['by'] }
        : {}),
      ...(typeof value['byId'] === 'string' && value['byId'] !== ''
        ? { byId: value['byId'] }
        : {}),
      ...(typeof draft === 'string' && draft !== '' ? { draft } : {}),
      ...(value['date'] > 0 ? { date: value['date'] } : {}),
      ...(typeof photo === 'number' ? { photo } : {}),
      ...(typeof mini === 'string' && mini !== '' ? { mini } : {}),
      ...(typeof title === 'string' ? { title } : {}),
      ...(kind === 'Dialog' ||
      kind === 'Group' ||
      kind === 'Channel' ||
      kind === 'Saved'
        ? { kind }
        : {}),
      ...(typeof order === 'string' ? { order } : {}),
      ...(typeof value['pinned'] === 'boolean'
        ? { pinned: value['pinned'] }
        : {}),
      ...(typeof value['archived'] === 'boolean'
        ? { archived: value['archived'] }
        : {}),
      ...(typeof value['muted'] === 'boolean' ? { muted: value['muted'] } : {}),
      ...(value['markedUnread'] === true ? { markedUnread: true } : {}),
      ...(typeof value['autoDelete'] === 'number'
        ? { autoDelete: value['autoDelete'] }
        : {}),
      ...(typeof value['canDeleteForAll'] === 'boolean'
        ? { canDeleteForAll: value['canDeleteForAll'] }
        : {}),
      ...(value['scheduled'] === true ? { scheduled: true } : {}),
      ...(typeof value['mentions'] === 'number'
        ? { mentions: value['mentions'] }
        : {}),
      ...(typeof value['reactions'] === 'number'
        ? { reactions: value['reactions'] }
        : {}),
      ...(typeof value['readInbox'] === 'string'
        ? { readInbox: value['readInbox'] }
        : {}),
      ...(value['forum'] === true ? { forum: true } : {}),
      ...(typeof value['thread'] === 'string'
        ? {
            thread: value['thread'],
            // Said also when it is not: an older row's is another topic's.
            threadName:
              typeof value['threadName'] === 'string'
                ? value['threadName']
                : undefined,
          }
        : {}),
      ...(isCarriage(carriage) ? { carriage } : {}),
      ...(isClosed(closed) ? { closed } : {}),
      ...(isBadge(badge) ? { badge } : {}),
      ...(isSimCard(sim) ? { sim } : {}),
      ...(value['encrypted'] === true ? { encrypted: true } : {}),
      ...(value['bot'] === true ? { bot: true } : {}),
      ...(value['muteForGood'] === true ? { muteForGood: true } : {}),
      ...(isOne(one) ? { one } : {}),
      ...(typeof value['readOutbox'] === 'string'
        ? { readOutbox: value['readOutbox'] }
        : {}),
      ...(Array.isArray(value['folders'])
        ? {
            folders: value['folders'].filter(
              (folder): folder is number => typeof folder === 'number',
            ),
          }
        : {}),
    },
  ]
}

/** Chat-list rows (last message, time, unread, receipt) for a logged-in account. */
export const accountFaces = async (id: string): Promise<Array<StoredFace>> => {
  const value = await accountCall(id, 'chat_previews').catch(() => [])
  return Array.isArray(value) ? value.flatMap(decodeFace) : []
}

export const beginLogin = async (
  id: string,
  apiId: number,
  apiHash: string,
  phone: string,
  qr: boolean,
): Promise<AuthResult> => {
  // A new Telegram account: its id is Telegram's from here on.
  accountNetworks.set(id, 'telegram')
  return decodeAuth(
    await accountCall(id, 'begin_login', {
      phone,
      qr,
      apiId: String(apiId),
      apiHash,
    }),
  )
}

export const submitCode = async (
  id: string,
  code: string,
): Promise<AuthResult> =>
  decodeAuth(await accountCall(id, 'submit_code', { code }))

export const submitEmail = async (
  id: string,
  address: string,
): Promise<AuthResult> =>
  decodeAuth(await accountCall(id, 'submit_email', { address }))

export const submitPassword = async (
  id: string,
  password: string,
): Promise<AuthResult> =>
  decodeAuth(await accountCall(id, 'submit_password', { password }))

export const pollAccount = async (id: string): Promise<AuthResult> =>
  decodeAuth(await accountCall(id, 'poll'))

/**
 * Starts logging in to a network other than Telegram as a new account `id`
 * (`<network>_begin_login`). From here on the id's commands go to that
 * network, `pollAccount` and `removeConnection` included. For a network's
 * login view (networkLogin.ts).
 *
 * `method` picks the way in where the network has more than one (Discord's
 * QR code or its login window); without it the shell begins the network's
 * first. `keys` are the way in where the network's site gives the person
 * keys for this app (Slack).
 *
 * `again` is the account whose person logs in again: Messenger and Instagram
 * then open their page in the browser that account used, and take no other
 * person's login from it.
 *
 * `beside`: a login that works while the network's own website is open too
 * (Google Messages).
 */
export const beginNetworkLogin = async (
  network: Exclude<Network, 'telegram'>,
  id: string,
  method?: LoginMethod,
  keys?: ReadonlyArray<string>,
  again?: string,
  phone?: string,
  beside?: boolean,
): Promise<AuthResult> => {
  accountNetworks.set(id, network)
  return decodeAuth(
    await accountCall(id, 'begin_login', {
      ...(keys !== undefined
        ? { method: { _tag: 'Keys', keys } }
        : method !== undefined && {
            method: {
              _tag: method,
              ...(phone !== undefined && { phone }),
            },
          }),
      ...(again !== undefined && { again }),
      ...(beside === true && { beside }),
    }),
  )
}

export const pollQr = pollAccount

export const removeConnection = async (id: string): Promise<void> => {
  await accountCall(id, 'logout')
}

/** Where an account's pushes go: a browser's Web Push subscription. */
export type PushAddress = {
  readonly endpoint: string
  /** P-256 public key, base64url without padding. */
  readonly p256dh: string
  /** Authentication secret, base64url without padding. */
  readonly auth: string
}

/**
 * Gives the account's network the address its pushes go to, as its website
 * registers a browser's subscription, or forgets it (`null`). Telegram:
 * TDLib's `registerDevice` (docs/plans/web-push.md).
 */
export const setPushAddress = async (
  id: string,
  address: PushAddress | null,
): Promise<void> => {
  await accountCall(id, 'set_push_address', { address })
}
