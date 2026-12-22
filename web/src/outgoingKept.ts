/*
 * What was on its way when the app closed (outgoing.ts). The page's message
 * goes with the page, and a client that uploads before there is a message
 * (WhatsApp's) has nothing to show for it either: without a word the person
 * would take it for sent. So this device keeps that a file was on its way,
 * its name and words and not its bytes, until the network has it or the
 * person removes it. It goes with its account (commands.ts `LogOut`).
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import { MediaKind } from './chatFace'

export const KEPT_KEY = 'crm-chat.outgoing'
/** The newest that are kept. */
const MOST = 50

export const Kept = Schema.Struct({
  key: Schema.String,
  accountId: Schema.String,
  chatId: Schema.String,
  /** Unix seconds. */
  date: Schema.Number,
  caption: Schema.String,
  files: Schema.Array(
    Schema.Struct({
      kind: MediaKind,
      name: Schema.String,
      mime: Schema.String,
      size: Schema.Number,
    }),
  ),
  /** Nothing else was on its way to the chat: a message there with neither
   *  its name nor its size is not another file's. */
  alone: Schema.optional(Schema.Boolean),
})
export type Kept = typeof Kept.Type

const decode = Schema.decodeUnknownOption(
  Schema.fromJsonString(Schema.Array(Kept)),
)

export const readKept = (): ReadonlyArray<Kept> => {
  try {
    return Option.getOrElse(
      decode(localStorage.getItem(KEPT_KEY) ?? '[]'),
      () => [],
    )
  } catch {
    // No storage here (blocked): nothing is kept.
    return []
  }
}

const write = (kept: ReadonlyArray<Kept>) => {
  try {
    localStorage.setItem(KEPT_KEY, JSON.stringify(kept.slice(-MOST)))
  } catch {
    // Storage is blocked or full: the message still shows in this page.
  }
}

export const now = (): number => Math.floor(Date.now() / 1000)

const keep = ({ alone, ...item }: Kept): void => {
  const others = readKept().filter(known => known.key !== item.key)
  const beside = others.some(known => known.chatId === item.chatId)
  write([
    ...others.map(({ alone: before, ...known }) =>
      before === true && known.chatId !== item.chatId
        ? { ...known, alone: true }
        : known,
    ),
    alone === true && !beside ? { ...item, alone: true } : item,
  ])
}

/** Keeps on this device that a send is on its way, for the next start. */
export const keepSend = (
  key: string,
  {
    accountId,
    chatId,
    caption,
    alone,
  }: {
    readonly accountId: string
    readonly chatId: string
    readonly caption: string
    readonly alone?: boolean | undefined
  },
  files: ReadonlyArray<{ readonly file: File; readonly kind: MediaKind }>,
): void =>
  keep({
    key,
    accountId,
    chatId,
    caption,
    date: now(),
    files: files.map(({ file, kind }) => ({
      kind,
      name: file.name,
      mime: file.type,
      size: file.size,
    })),
    alone: alone === true,
  })

const without = (gone: (item: Kept) => boolean): void => {
  const kept = readKept()
  if (kept.some(gone)) {
    write(kept.filter(item => !gone(item)))
  }
}

/** The network has it, or the person removed it. */
export const forget = (keys: ReadonlyArray<string>): void =>
  without(item => keys.includes(item.key))

/** Nothing of an account that was logged out stays, not even what another
 *  window of the app kept. */
export const forgetAccount = (accountId: string): void =>
  without(item => item.accountId === accountId)
