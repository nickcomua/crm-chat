/*
 * What was on its way when the app closed (outgoing.ts). The page's message
 * goes with the page, and a client that uploads before there is a message
 * (WhatsApp's) has nothing to show for it either: without a word the person
 * would take it for sent. So this device keeps that a file was on its way,
 * its name and words and not its bytes, until the network has it or the
 * person removes it.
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

const keep = (item: Kept): void =>
  write([...readKept().filter(known => known.key !== item.key), item])

/** Keeps on this device that a send is on its way, for the next start. */
export const keepSend = (
  key: string,
  { accountId, chatId, caption }: Omit<Kept, 'key' | 'date' | 'files'>,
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
  })

/** The network has it, or the person removed it. */
export const forget = (keys: ReadonlyArray<string>): void => {
  const kept = readKept()
  if (kept.some(item => keys.includes(item.key))) {
    write(kept.filter(item => !keys.includes(item.key)))
  }
}
