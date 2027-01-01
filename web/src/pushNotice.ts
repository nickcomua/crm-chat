// What a Telegram Web Push shows, read by the service worker
// (pushWorker.ts) from the push alone: the worker cannot run the Telegram
// client, which lives in the open tab's worker. docs/plans/web-push.md.
//
// The browser has already decrypted the push (Telegram sends `aesgcm`); the
// text is the JSON Telegram's web clients get: `loc_key` (what happened),
// `title` and `description` (what to show), `custom` (the chat and message),
// `mute`, `custom.silent`.

import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

/** The worker's scopes: one per account, under the site's base path. */
export const PUSH_SCOPE_DIR = 'push/'

/** The scope of an account's worker, under `base` (the site's base URL). */
export const scopeFor = (base: string, account: string): string =>
  new URL(`${PUSH_SCOPE_DIR}${encodeURIComponent(account)}/`, base).href

/** The account a worker's scope is for. */
export const accountOfScope = (scope: string): Option.Option<string> => {
  const match = /\/push\/([^/]+)\/$/.exec(new URL(scope).pathname)
  return match?.[1] === undefined
    ? Option.none()
    : Option.some(decodeURIComponent(match[1]))
}

/** The site itself, from a worker's scope: two levels up. */
export const siteOfScope = (scope: string): string =>
  new URL('../../', scope).href

const Id = Schema.Union([Schema.String, Schema.Number])

const Custom = Schema.Struct({
  from_id: Schema.optional(Id),
  chat_id: Schema.optional(Id),
  channel_id: Schema.optional(Id),
  silent: Schema.optional(Id),
  msg_id: Schema.optional(Id),
})

const TelegramPush = Schema.Struct({
  loc_key: Schema.optional(Schema.String),
  title: Schema.optional(Schema.String),
  description: Schema.optional(Schema.String),
  mute: Schema.optional(Id),
  custom: Schema.optional(Custom),
})
type TelegramPush = typeof TelegramPush.Type

const decodePush = Schema.decodeUnknownOption(
  Schema.fromJsonString(Schema.Unknown),
)
const decodeTelegram = Schema.decodeUnknownOption(TelegramPush)

/** What the worker does with a push. */
export type PushAction =
  /** One notification per chat: a new one replaces the one before. */
  | {
      readonly _tag: 'Show'
      readonly tag: string
      readonly title: string
      /** '': only that there is a message. */
      readonly body: string
      readonly silent: boolean
      /** The page's chat id, or '' when the push did not say. */
      readonly chatId: string
      /** Telegram's number of the message in its chat, or ''. */
      readonly message: string
    }
  /** The chat was read or its messages deleted elsewhere. */
  | { readonly _tag: 'Close'; readonly tag: string }
  | { readonly _tag: 'Nothing' }

/** Pushes that take a chat's notification down rather than show one. */
const CLOSING = new Set(['READ_HISTORY', 'READ_REACTION', 'MESSAGE_DELETED'])
/** Pushes Telegram says are not for showing. */
const QUIET = new Set(['MESSAGE_MUTED', 'SESSION_REVOKE', 'READ_STORIES'])

/** A supergroup's or channel's TDLib chat id is -(10^12 + its id). */
const CHANNEL_BASE = 1_000_000_000_000

const asNumber = (id: string | number | undefined): number | undefined => {
  if (id === undefined || id === '') {
    return undefined
  }
  const value = Number(id)
  return Number.isSafeInteger(value) && value !== 0 ? value : undefined
}

/**
 * The TDLib chat id a push is about: a person by `from_id`, a basic group
 * by `-chat_id`, a supergroup or channel by `-(10^12 + channel_id)`.
 */
export const tdlibChatOf = (push: TelegramPush): number | undefined => {
  const custom = push.custom
  if (custom === undefined) {
    return undefined
  }
  const channel = asNumber(custom.channel_id)
  if (channel !== undefined) {
    return -(CHANNEL_BASE + Math.abs(channel))
  }
  const chat = asNumber(custom.chat_id)
  if (chat !== undefined) {
    return -Math.abs(chat)
  }
  return asNumber(custom.from_id)
}

/** The notification tag of an account's chat (`''` chat: the account's). */
export const tagFor = (account: string, chatId: string): string =>
  chatId === '' ? `${account}:` : chatId

const generic = (account: string): PushAction => ({
  _tag: 'Show',
  tag: tagFor(account, ''),
  title: 'Telegram',
  body: '',
  silent: false,
  chatId: '',
  message: '',
})

/** The push's fields, also when Telegram wraps them in `data`. */
const fields = (value: unknown): Option.Option<TelegramPush> => {
  const inner =
    typeof value === 'object' &&
    value !== null &&
    !('loc_key' in value) &&
    'data' in value
      ? value.data
      : value
  return decodeTelegram(inner)
}

/** What the worker does with the decrypted text of an account's push. */
export const pushAction = (account: string, text: string): PushAction => {
  const parsed = Option.flatMap(decodePush(text), fields)
  if (Option.isNone(parsed)) {
    return generic(account)
  }
  const push = parsed.value
  const key = push.loc_key ?? ''
  const tdlib = tdlibChatOf(push)
  const chatId = tdlib === undefined ? '' : `${account}:${tdlib}`
  if (CLOSING.has(key)) {
    return chatId === ''
      ? { _tag: 'Nothing' }
      : { _tag: 'Close', tag: tagFor(account, chatId) }
  }
  if (QUIET.has(key) || String(push.mute ?? '') === '1') {
    return { _tag: 'Nothing' }
  }
  if (key === '') {
    return generic(account)
  }
  const title = push.title?.trim() ?? ''
  const body = push.description?.trim() ?? ''
  return {
    _tag: 'Show',
    tag: tagFor(account, chatId),
    title: title === '' ? 'Telegram' : title,
    body,
    silent: String(push.custom?.silent ?? '') === '1',
    chatId,
    message: String(push.custom?.msg_id ?? ''),
  }
}

/** What a notification carries for its click. */
export const NoticeData = Schema.Struct({
  account: Schema.String,
  chatId: Schema.String,
})
export type NoticeData = typeof NoticeData.Type

/** The message an open tab gets when one of its notifications is clicked. */
export const NotifiedMessage = Schema.Struct({
  type: Schema.Literal('crm:notified-chat'),
  chatId: Schema.String,
})
export type NotifiedMessage = typeof NotifiedMessage.Type

/** The query parameter a clicked notification opens the site with. */
export const NOTIFIED_PARAM = 'chat'
