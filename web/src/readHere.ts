/**
 * What was read on this device while the network still counts it unread:
 * a read mark waits for a connection, or failed, or ghost mode keeps it
 * here on a network that would tell others (`readHow` in ghost.ts). The
 * chat's number goes at once all the same, as in Telegram's own apps, and
 * comes back with what is new since. Nobody is told by this: only `MarkRead`
 * tells, and it goes by ghost mode.
 *
 * Kept in localStorage, so that a restart leaves it read. The topics of a
 * forum are in topicsHere.ts.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import * as Stream from 'effect/Stream'
import { Subscription } from 'effect/ui'

import {
  type ChatFace,
  type ChatLine,
  type StoredFace,
  emptyFace,
  facesById,
} from './chatFace'
import { readHow } from './ghost'
import type { Model } from './main'
import { Message } from './message'
import { readForumHere } from './topicsHere'

/** Of the chat's unread `count`, all up to the message `upTo`. */
export const ReadHere = Schema.Struct({
  count: Schema.Number,
  upTo: Schema.optional(Schema.String),
  // When the chat's newest message then was written.
  date: Schema.optional(Schema.Number),
  // The mark made by hand was taken off as well.
  marked: Schema.optional(Schema.Boolean),
  // Of a forum: every topic was read, up to `date`.
  whole: Schema.optional(Schema.Boolean),
})
export type ReadHere = typeof ReadHere.Type
type Reads = Readonly<Record<string, ReadHere>>
type Counted = Pick<StoredFace, 'id' | 'unread' | 'unreadAtLeast'> &
  Partial<
    Pick<StoredFace, 'date' | 'markedUnread' | 'mentions' | 'receipt'>
  > & {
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

/** Whether the others wrote after what was read here: after a restart the
 *  network's number may be as it was, of other messages. */
const isNewer = (face: Counted, read: ReadHere): boolean =>
  read.date !== undefined &&
  (face.date ?? 0) > read.date &&
  (face.receipt ?? 'none') === 'none'

/** How many came after what was read here. */
export const since = (face: Counted, read: ReadHere): number =>
  Math.max(
    0,
    face.unread - read.count,
    // The network may take the read mark and count a new message at once:
    // the same number then stands for another message.
    Math.min(face.unread, linesSince(face.lines, read.upTo)),
    Math.min(face.unread, isNewer(face, read) ? 1 : 0),
  )

/** The face as this device shows it: without what was read here. */
export const faceHere = <F extends Counted>(reads: Reads, face: F): F => {
  const read = reads[face.id]
  if (read === undefined) {
    return face
  }
  const unread = read.count === 0 ? face.unread : since(face, read)
  return {
    ...face,
    unread,
    // Of a number that may be too low, what is left may be too.
    ...(read.count === 0 || unread > 0 ? {} : { unreadAtLeast: false }),
    ...(unread === 0 && (face.mentions ?? 0) > 0 ? { mentions: 0 } : {}),
    ...(read.marked === true && face.markedUnread === true
      ? { markedUnread: false }
      : {}),
  }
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
 * (after a jump to an older one): those were not seen, unless the whole chat
 * is marked read (`all`, a forum with every topic), or it is while the network
 * is told to read all of it (`row`): news of the row that is on its way then
 * has the count as it was.
 */
export const readNow = (
  model: Pick<Model, 'faces' | 'readHere' | 'topics'>,
  chatId: string,
  all: boolean | 'row' = false,
): Reads => {
  const face = model.faces.find(known => known.id === chatId)
  const was = model.readHere[chatId]
  if (
    face === undefined ||
    (all === false && face.newer !== undefined) ||
    (face.unread === 0 &&
      face.markedUnread !== true &&
      was === undefined &&
      !(
        all !== false &&
        model.topics[chatId]?.topics.some(topic => topic.unread > 0) === true
      ))
  ) {
    return model.readHere
  }
  const upTo =
    face.lines.filter(line => !line.mine && line.id !== undefined).at(-1)?.id ??
    was?.upTo
  const marked = face.markedUnread === true
  if (
    all === false &&
    was?.count === face.unread &&
    was.upTo === upTo &&
    was.date === face.date &&
    (was.marked === true) === marked
  ) {
    return model.readHere
  }
  const reads = {
    ...model.readHere,
    [chatId]: {
      count: face.unread,
      ...(upTo === undefined ? {} : { upTo }),
      ...(face.date === undefined ? {} : { date: face.date }),
      ...(marked ? { marked } : {}),
    },
  }
  return all !== false && face.forum === true
    ? readForumHere(model, reads, face)
    : reads
}

/** The chat was marked unread by hand after it was read here. */
export const unreadAgain = (reads: Reads, chatId: string): Reads => {
  const read = reads[chatId]
  if (read?.marked !== true) {
    return reads
  }
  const { marked: _marked, ...rest } = read
  return { ...reads, [chatId]: rest }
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
  const changes = incoming.flatMap(({ id, unread, date, markedUnread }) => {
    const before = facesById(model.faces).get(id)
    const seen =
      Option.contains(model.maybeOpenChatId, id) &&
      !model.appLock.locked &&
      before?.newer === undefined
    const read = model.readHere[id]
    // What comes to the chat open here is read as it comes.
    if (
      unread > 0 &&
      seen &&
      (read !== undefined || readHow(model, id) === 'here')
    ) {
      const upTo = date ?? read?.date
      return [
        [
          id,
          {
            ...read,
            count: unread,
            ...(upTo === undefined ? {} : { date: upTo }),
          },
        ] as const,
      ]
    }
    if (read === undefined) {
      return []
    }
    const counted =
      before !== undefined
        ? settledOne(read, before, unread)
        : // The first word after a restart.
          unread === 0
          ? undefined
          : { ...read, count: Math.min(read.count, unread) }
    // The mark made by hand is still there for the others of its devices.
    if (read.marked === true && markedUnread === true) {
      return [[id, { ...read, count: 0, ...counted }] as const]
    }
    const { marked: _marked, ...rest } = counted ?? { count: 0 }
    return [[id, counted === undefined ? undefined : rest] as const]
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

/** What was read here is no more once its account is logged out. */
export const without = (reads: Reads, accountId: string): Reads =>
  Object.fromEntries(
    Object.entries(reads).filter(([id]) => !id.startsWith(`${accountId}:`)),
  )

const KEY = 'crm-chat.read-here'
const Kept = Schema.fromJsonString(Schema.Record(Schema.String, ReadHere))
const decode = Schema.decodeUnknownOption(Kept)

/** What this device kept of it, as the page starts. */
export const kept = (): Reads => {
  try {
    return Option.getOrElse(decode(localStorage.getItem(KEY) ?? ''), () => ({}))
  } catch {
    return {}
  }
}

/** Keeps it, each time it changes. */
export const keptSubscriptions = (
  model: Pick<Model, 'readHere' | 'fixturePreview' | 'starting'>,
) => {
  if (model.fixturePreview || model.starting) {
    return []
  }
  const json = JSON.stringify(model.readHere)
  return [
    Subscription.make('read-here', json, () =>
      Stream.fromEffect(
        Effect.sync(() => {
          try {
            localStorage.setItem(KEY, json)
          } catch {
            // No storage: kept until the page closes.
          }
          return Message.CompletedQuietly()
        }),
      ),
    ),
  ]
}
