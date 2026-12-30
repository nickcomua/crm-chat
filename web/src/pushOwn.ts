/**
 * Web Push with several own Telegram accounts (docs/plans/own-accounts.md):
 * every account has its own push worker, so a message in a group two of them
 * are in comes to two. The first to hear of it shows it; and what one own
 * account writes to another shows nothing. The page leaves here who is
 * oneself and which chats are the same (ownChatsTold.ts). The workers load
 * this file, so it imports nothing of the page.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { isTelegramChannel } from './one'
import type { PushAction } from './pushNotice'

export const OwnTable = Schema.Struct({
  accounts: Schema.Record(
    Schema.String,
    Schema.Struct({ network: Schema.String, user: Schema.String }),
  ),
  // The chats several accounts have, by the name they share (one.ts).
  chats: Schema.Record(Schema.String, Schema.Unknown),
})
export type OwnTable = typeof OwnTable.Type

/** Messages that were shown: `<chat's name> <message>`, by account. */
const Shown = Schema.Array(
  Schema.Struct({ message: Schema.String, account: Schema.String }),
)
type Shown = typeof Shown.Type

// The worker reads no localStorage: a cache of its own.
const CACHE = 'crm-chat-own'
const TABLE = 'https://crm-chat.invalid/own-chats'
const SHOWN = 'https://crm-chat.invalid/own-shown'

/** One account's push may lag behind another's by as many messages. */
const MOST = 200

/** What a push of `account` says, for all own accounts. */
export const ownPush = (
  table: OwnTable,
  shown: Shown,
  account: string,
  action: PushAction,
): { readonly show: boolean; readonly shown: Shown } => {
  if (action._tag !== 'Show' || action.chatId === '') {
    return { show: true, shown }
  }
  const chat = action.chatId.slice(account.length + 1)
  const isOwn = Object.entries(table.accounts).some(
    ([id, { network, user }]) =>
      id !== account && network === 'telegram' && user === chat,
  )
  if (isOwn) {
    return { show: false, shown }
  }
  const name = `telegram g ${chat}`
  // Only what every member numbers alike is known by its number.
  if (!isTelegramChannel(chat) || action.message === '') {
    return { show: true, shown }
  }
  if (!Object.hasOwn(table.chats, name)) {
    return { show: true, shown }
  }
  const message = `${name} ${action.message}`
  const before = shown.find(one => one.message === message)
  return before === undefined
    ? { show: true, shown: [...shown, { message, account }].slice(-MOST) }
    : { show: before.account === account, shown }
}

const read = async <A>(
  cache: Cache,
  key: string,
  decode: (value: unknown) => Option.Option<A>,
): Promise<Option.Option<A>> => {
  const kept = await cache.match(key)
  return kept === undefined ? Option.none() : decode(await kept.json())
}
const decodeTable = Schema.decodeUnknownOption(OwnTable)
const decodeShown = Schema.decodeUnknownOption(Shown)

/** The page leaves the table; with one account none is needed. */
export const keepOwnTable = async (table: OwnTable): Promise<void> => {
  const telegram = Object.values(table.accounts).filter(
    ({ network }) => network === 'telegram',
  )
  if (telegram.length > 1 || (await caches.has(CACHE))) {
    const cache = await caches.open(CACHE)
    await cache.put(TABLE, Response.json(table))
  }
}

/** Whether this worker, `account`'s, shows the push; notes that it does. */
export const showsPush = async (
  account: string,
  action: PushAction,
): Promise<boolean> => {
  if (!(await caches.has(CACHE))) {
    return true
  }
  // The accounts' workers hear of a message at the same moment.
  return navigator.locks.request(CACHE, async () => {
    const cache = await caches.open(CACHE)
    const table = await read(cache, TABLE, decodeTable)
    if (Option.isNone(table)) {
      return true
    }
    const before = Option.getOrElse(
      await read(cache, SHOWN, decodeShown),
      (): Shown => [],
    )
    const { show, shown } = ownPush(table.value, before, account, action)
    if (shown !== before) {
      await cache.put(SHOWN, Response.json(shown))
    }
    return show
  })
}
