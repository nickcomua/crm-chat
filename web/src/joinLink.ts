/**
 * Links to chats and joining them, as the client answers
 * (crates/telegram's `join.rs`): what a Telegram link opens, whether the
 * account is in a chat, and joining by Join or by an invite link.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'

import { StoredFace } from './chatFace'
import type { Network } from './networks'
import { accountCall, decodeFace } from './telegram'

/** Whether the account is in a chat and may join it. */
export const Membership = Schema.Struct({
  // In it, or a chat with nothing to join (a private chat).
  member: Schema.Boolean,
  // Telegram lets the account join it: a public group or channel.
  canJoin: Schema.Boolean,
  // Joining sends a request the chat's admins approve.
  request: Schema.Boolean,
  // Only members write; a discussion group may let anyone comment.
  joinToSend: Schema.Boolean,
  // Joining now.
  busy: Schema.optional(Schema.Boolean),
})
export type Membership = typeof Membership.Type

/** What an invite link leads to, before joining. */
export const InviteInfo = Schema.Struct({
  link: Schema.String,
  title: Schema.String,
  kind: Schema.Literals(['Group', 'Channel']),
  description: Schema.String,
  members: Schema.Number,
  photo: Schema.optional(Schema.Number),
  mini: Schema.optional(Schema.String),
  request: Schema.Boolean,
  // The account is in the chat already: the link opens it.
  member: Schema.Boolean,
})
export type InviteInfo = typeof InviteInfo.Type

/** The invite link's dialog: what it leads to, the chat when the account can see it, and whether it is joining. */
export const InviteDialog = Schema.Struct({
  // The account the link was opened with, which is the one that joins.
  accountId: Schema.String,
  info: InviteInfo,
  face: Schema.optional(StoredFace),
  busy: Schema.Boolean,
})
export type InviteDialog = typeof InviteDialog.Type

/** What a link opens. */
export const LinkTarget = UiSchema.TaggedEnum({
  // An invite: what it leads to, and the chat when the account can see it.
  Invite: { info: InviteInfo, face: Schema.optional(StoredFace) },
  // A chat (one the account is not in opens as a preview, with Join).
  Chat: { face: StoredFace, membership: Membership },
  // A chat on the history around a message.
  Message: {
    face: StoredFace,
    membership: Membership,
    messageId: Schema.String,
  },
  // A bot's chat, and the word its link starts it with.
  Bot: { face: StoredFace, start: Schema.String },
  // Not a link to a chat: it opens outside the app.
  External: {},
  Notice: { reason: Schema.String },
})
export type LinkTarget = typeof LinkTarget.Type

/** Joining's outcome. */
export const JoinResult = UiSchema.TaggedEnum({
  Joined: { face: StoredFace },
  // A request went to the chat's admins.
  Requested: {},
  Failed: { error: Schema.String },
})
export type JoinResult = typeof JoinResult.Type

/**
 * Message requests (networks with them: `requests`): a stranger's chats,
 * kept apart from the list until accepted, every account's together.
 * `asked`: the accounts whose requests are asked for, again now and then.
 */
export const Requests = Schema.Struct({
  asked: Schema.Array(Schema.String),
  faces: Schema.Array(StoredFace),
  // The list of them shows in place of the chats.
  open: Schema.Boolean,
})
export type Requests = typeof Requests.Type

export const noRequests: Requests = { asked: [], faces: [], open: false }

/** The page's messages for joining and links (spread into `Message`). */
export const joinMessages = {
  // The account's message requests, as the client lists them (absent
  // when it could not say).
  LoadedRequests: {
    accountId: Schema.String,
    faces: Schema.optional(Schema.Array(StoredFace)),
  },
  // "Message requests" over the chat list: their list, or back.
  ClickedRequests: {},
  // A request's Accept, and how it went.
  ClickedAcceptRequest: { chatId: Schema.String },
  AcceptedRequest: {
    accountId: Schema.String,
    chatId: Schema.String,
    result: JoinResult,
  },
  // What a Telegram link the person tapped opens.
  FoundLinkTarget: {
    accountId: Schema.String,
    url: Schema.String,
    target: LinkTarget,
  },
  // Whether the account is in a chat opened from search or a forward.
  LoadedMembership: {
    accountId: Schema.String,
    chatId: Schema.String,
    membership: Membership,
  },
  // Join, in place of the composer.
  ClickedJoin: { chatId: Schema.String },
  // How joining went: `chatId` for Join, absent for an invite link.
  JoinedChat: {
    accountId: Schema.String,
    chatId: Schema.optional(Schema.String),
    result: JoinResult,
  },
  // The invite link's dialog: Join (or Request to join), Open, Cancel.
  ClickedInviteJoin: {},
  ClickedInviteOpen: {},
  ClosedInvite: {},
}

/**
 * Whether the app opens a link itself: Telegram's (`t.me`, `telegram.me`,
 * `tg:`). The client decides what one leads to, and the page opens any
 * other outside (`External`).
 */
export const isTelegramLink = (url: string): boolean =>
  /^\s*(?:tg:|(?:https?:\/\/)?(?:www\.)?(?:t\.me|telegram\.me|telegram\.dog)(?:\/|$))/i.test(
    url,
  )

/** Discord's links to a server's invite, a channel or a message. */
const isDiscordLink = (url: string): boolean =>
  /^\s*(?:https?:\/\/)?(?:www\.)?(?:discord\.gg\/|(?:(?:ptb|canary)\.)?discord(?:app)?\.com\/(?:invite|channels)\/)/i.test(
    url,
  )

/** Whose client says what a link leads to, when it is a network's own. */
export const linkNetwork = (url: string): Network | undefined =>
  isTelegramLink(url) ? 'telegram' : isDiscordLink(url) ? 'discord' : undefined

const decodeMembership = Schema.decodeUnknownOption(Membership)
const decodeInvite = Schema.decodeUnknownOption(InviteInfo)

const TdTarget = Schema.Union([
  Schema.TaggedStruct('Invite', {
    invite: Schema.Unknown,
    chat: Schema.optional(Schema.Unknown),
  }),
  Schema.TaggedStruct('Chat', {
    chat: Schema.Unknown,
    membership: Schema.Unknown,
  }),
  Schema.TaggedStruct('Message', {
    chat: Schema.Unknown,
    membership: Schema.Unknown,
    messageId: Schema.String,
  }),
  Schema.TaggedStruct('Bot', { chat: Schema.Unknown, start: Schema.String }),
  Schema.TaggedStruct('External', {}),
  Schema.TaggedStruct('Notice', { reason: Schema.String }),
])
const decodeTarget = Schema.decodeUnknownOption(TdTarget)

const TdJoined = Schema.Union([
  Schema.TaggedStruct('Joined', { chat: Schema.Unknown }),
  Schema.TaggedStruct('Requested', {}),
])
const decodeJoined = Schema.decodeUnknownOption(TdJoined)

const failed = (): Error =>
  new Error('Telegram could not complete the request.')

const required = <A>(value: Option.Option<A>): A =>
  Option.getOrThrowWith(value, failed)

const faceOf = (value: unknown): StoredFace => {
  const face = decodeFace(value)[0]
  if (face === undefined) {
    throw failed()
  }
  return face
}

/** What a Telegram link opens: an invite, a chat, a post, or a notice. */
export const openNetworkLink = async (
  id: string,
  url: string,
): Promise<LinkTarget> => {
  const target = required(
    decodeTarget(await accountCall(id, 'open_link', { url })),
  )
  switch (target._tag) {
    case 'Invite': {
      const face =
        target.chat === undefined ? undefined : decodeFace(target.chat)[0]
      return LinkTarget.Invite({
        info: required(decodeInvite(target.invite)),
        ...(face === undefined ? {} : { face }),
      })
    }
    case 'Chat':
      return LinkTarget.Chat({
        face: faceOf(target.chat),
        membership: required(decodeMembership(target.membership)),
      })
    case 'Message':
      return LinkTarget.Message({
        face: faceOf(target.chat),
        membership: required(decodeMembership(target.membership)),
        messageId: target.messageId,
      })
    case 'Bot':
      return LinkTarget.Bot({
        face: faceOf(target.chat),
        start: target.start,
      })
    case 'External':
      return LinkTarget.External()
    case 'Notice':
      return LinkTarget.Notice({ reason: target.reason })
  }
}

/** Whether the account is in a chat and may join it. */
export const chatMembership = async (
  id: string,
  chatId: string,
): Promise<Membership> =>
  required(decodeMembership(await accountCall(id, 'membership', { chatId })))

const joinedFrom = (value: unknown): JoinResult => {
  const joined = required(decodeJoined(value))
  return joined._tag === 'Joined'
    ? JoinResult.Joined({ face: faceOf(joined.chat) })
    : JoinResult.Requested()
}

/** The chats waiting among the account's message requests. */
export const messageRequests = async (
  id: string,
): Promise<Array<StoredFace>> => {
  const value = await accountCall(id, 'message_requests')
  return Array.isArray(value) ? value.flatMap(decodeFace) : []
}

/** Joins a public group or channel. */
export const joinChat = async (
  id: string,
  chatId: string,
): Promise<JoinResult> =>
  joinedFrom(await accountCall(id, 'join_chat', { chatId }))

/** Joins the chat an invite link leads to, or asks to. */
export const joinByInvite = async (
  id: string,
  link: string,
): Promise<JoinResult> =>
  joinedFrom(await accountCall(id, 'join_by_invite', { link }))
