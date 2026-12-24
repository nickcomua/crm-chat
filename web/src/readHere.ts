/**
 * What was read on this device while the network still counts it unread:
 * a read mark waits for a connection, or failed, or ghost mode keeps it
 * here. The chat's number goes at once all the same, as in Telegram's own
 * apps, and comes back with what is new since. Nobody is told by this: only
 * `MarkRead` tells, and it goes by ghost mode.
 *
 * Kept while the page runs, not over a restart: the number is the network's
 * again then, until the chat is opened or the network took the read mark.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import {
  type ChatFace,
  type ChatLine,
  type StoredFace,
  emptyFace,
  facesById,
} from './chatFace'
import { isGhost } from './ghost'
import type { Model } from './main'

/** Of the chat's unread `count`, all up to the message `upTo`. */
export const ReadHere = Schema.Struct({
  count: Schema.Number,
  upTo: Schema.optional(Schema.String),
})
export type ReadHere = typeof ReadHere.Type
type Reads = Readonly<Record<string, ReadHere>>
type Counted = Pick<StoredFace, 'id' | 'unread' | 'unreadAtLeast'> & {
  readonly lines: ReadonlyArray<ChatLine>
}

/** How many of the others' messages the page has after the one read last. */
const linesSince = (
  lines: ReadonlyArray<ChatLine>,
  upTo: string | undefined,
): number => {
  const at = upTo === undefined ? -1 : lines.findIndex(line => line.id === upTo)
  return at < 0
    ? 0
    : lines
        .slice(at + 1)
        .filter(line => !line.mine && line.service === undefined).length
}

const since = (face: Counted, read: ReadHere): number =>
  Math.max(
    0,
    face.unread - read.count,
    // The network may take the read mark and count a new message at once:
    // the same number then stands for another message.
    Math.min(face.unread, linesSince(face.lines, read.upTo)),
  )

/** The face as this device shows it: without what was read here. */
export const faceHere = <F extends Counted>(reads: Reads, face: F): F => {
  const read = reads[face.id]
  return read === undefined || read.count === 0
    ? face
    : { ...face, unread: since(face, read), unreadAtLeast: false }
}

/** A chat's face as this device shows it, or an empty one. */
export const shownFace = (
  model: Pick<Model, 'faces' | 'readHere'>,
  chatId: string,
): ChatFace => {
  const face = facesById(model.faces).get(chatId)
  return face === undefined ? emptyFace : faceHere(model.readHere, face)
}

/** Unread here: by its count, or marked so by hand. */
export const isUnread = (face: ChatFace): boolean =>
  face.unread > 0 || face.markedUnread === true

/**
 * The open chat was read down to its newest message: all the network counts
 * unread in it now is read here. Not while its newest messages are not shown
 * (after a jump to an older one): those were not seen.
 */
export const readNow = (
  model: Pick<Model, 'faces' | 'readHere'>,
  chatId: string,
): Reads => {
  const face = model.faces.find(known => known.id === chatId)
  const was = model.readHere[chatId]
  if (
    face === undefined ||
    face.newer !== undefined ||
    (face.unread === 0 && was === undefined)
  ) {
    return model.readHere
  }
  const upTo =
    face.lines.filter(line => !line.mine && line.id !== undefined).at(-1)?.id ??
    was?.upTo
  return was?.count === face.unread && was.upTo === upTo
    ? model.readHere
    : { ...model.readHere, [chatId]: { count: face.unread, upTo } }
}

/** What is still read here only once the network counted anew. */
const settledOne = (
  read: ReadHere,
  before: Counted,
  unread: number,
): ReadHere | undefined => {
  const fewer = before.unread - unread
  // Taken: what is left is what came since.
  if (unread === 0 || (fewer > 0 && unread <= since(before, read))) {
    return undefined
  }
  if (fewer <= 0) {
    return read
  }
  // Part of it was read elsewhere, or a message was deleted: one read here,
  // unless the page has fewer new ones than that would leave.
  const count = Math.max(
    read.count - fewer,
    Math.min(read.count, unread - linesSince(before.lines, read.upTo)),
  )
  return count <= 0 ? undefined : { ...read, count }
}

/** After the network's word on these chats (`incoming`), before they merge. */
export const settled = (
  model: Model,
  incoming: ReadonlyArray<StoredFace>,
): Reads => {
  const changes = incoming.flatMap(({ id, unread }) => {
    const before = facesById(model.faces).get(id)
    const seen =
      Option.contains(model.maybeOpenChatId, id) &&
      !model.appLock.locked &&
      before?.newer === undefined
    const read = model.readHere[id]
    // What comes to the chat open here is read as it comes.
    if (unread > 0 && seen && (read !== undefined || isGhost(model, id))) {
      return [[id, { ...read, count: unread }] as const]
    }
    return read === undefined || before === undefined
      ? []
      : [[id, settledOne(read, before, unread)] as const]
  })
  if (changes.length === 0) {
    return model.readHere
  }
  const next: Record<string, ReadHere> = { ...model.readHere }
  for (const [id, read] of changes) {
    if (read === undefined) {
      delete next[id]
    } else {
      next[id] = read
    }
  }
  return next
}
