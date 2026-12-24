/**
 * The "Unread messages" line over the first message that was unread when its
 * chat was opened, as in Telegram's apps. Networks count a chat's unread
 * messages and do not say which they are: they are the last ones that are
 * not the account's own, so the line's place is counted back from the newest
 * message, through the older pages as those load. It stays there until the
 * chat is left or the account writes in it.
 */
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'

import type { ChatLine } from './chatFace'

export const UnreadMark = Schema.Struct({
  chatId: Schema.String,
  // The first unread message, once a loaded page has it; before that, how
  // many unread ones are older than what is loaded.
  messageId: Schema.optional(Schema.String),
  older: Schema.Number,
  // The last message read as the chat was opened, where the network says it
  // and its ids are in sending order. A count can be short of the truth
  // (Discord's is counted from one page of history), this is not.
  lastRead: Schema.optional(Schema.String),
  // The thread opens at the line, and stays there until its end shows.
  opensHere: Schema.Boolean,
  // The last message read, while the history around it is on its way: the
  // unread ones begin before the newest page.
  seeking: Schema.optional(Schema.String),
})
export type UnreadMark = typeof UnreadMark.Type

// The message a line is of: one with several files is a line for each on
// Discord, `<id>`, `<id>#1`, `<id>#2`.
const ownerOf = (id: string): string => id.split('#', 1)[0] ?? id

/** Whether the network said which message was read last. */
const isKnown = (lastRead: string | undefined): lastRead is string =>
  lastRead !== undefined && lastRead !== '' && lastRead !== '0'

/** Whether one message id is past another, both numbers in sending order;
 *  undefined where one is not. They may be too long for a JavaScript number. */
export const isPast = (id: string, other: string): boolean | undefined => {
  const [one, two] = [ownerOf(id), ownerOf(other)]
  return !/^\d+$/.test(one) || !/^\d+$/.test(two)
    ? undefined
    : one.length === two.length
      ? one > two
      : one.length > two.length
}

/**
 * The line of a chat being opened with `unread` messages. `atLeast`: there
 * may be more of them, so without `lastRead` nobody knows where they begin,
 * and there is no line rather than one at the wrong place.
 */
export const markOf = (
  chatId: string,
  unread: number,
  lastRead?: string,
  atLeast = false,
): Option.Option<UnreadMark> =>
  unread > 0 && !(atLeast && !isKnown(lastRead))
    ? Option.some({
        chatId,
        // Nothing is counted back from a number that may be too low.
        older: atLeast ? Number.MAX_SAFE_INTEGER : unread,
        opensHere: true,
        ...(isKnown(lastRead) ? { lastRead } : {}),
      })
    : Option.none()

/**
 * The line with one more page loaded: `lines`, just older than what the mark
 * counted before. A thread whose first page has no place for it opens at the
 * newest message, and the line is met on the way up; or around the last
 * message read, where the network says which that is (`markAround`).
 */
export const markPage = (
  mark: UnreadMark,
  lines: ReadonlyArray<ChatLine>,
): UnreadMark => {
  if (mark.messageId !== undefined) {
    return mark
  }
  const theirs = lines.filter(line => !line.mine && line.id !== undefined)
  const { lastRead } = mark
  const past = (line: ChatLine): boolean | undefined =>
    lastRead === undefined || line.id === undefined
      ? undefined
      : isPast(line.id, lastRead)
  if (lines.some(line => past(line) === false)) {
    // The last message read is in this page or after it.
    const next = theirs.find(line => past(line) === true)
    return next?.id === undefined
      ? { ...mark, older: 0, opensHere: false }
      : { ...mark, messageId: next.id, older: 0 }
  }
  // All of the page is unread, and more than was counted.
  const short =
    mark.older < theirs.length && theirs.every(line => past(line) === true)
  const first = short ? undefined : theirs.at(-mark.older)
  return first?.id === undefined
    ? {
        ...mark,
        older: short ? 1 : mark.older - theirs.length,
        opensHere: false,
      }
    : { ...mark, messageId: first.id, older: 0 }
}

/** What to load the history around, when the first page has no place for the
 *  line: the last message read, asked for once. */
export const readBefore = (
  mark: UnreadMark,
  lastRead: string | undefined,
): string | undefined =>
  mark.messageId !== undefined || mark.older <= 0 || !isKnown(lastRead)
    ? undefined
    : lastRead

/**
 * The line in the history around the last message read (`mark.seeking`):
 * over the first message after it that is not the account's own. `after`
 * tells what follows it when it is not in the page, as a deleted one.
 */
export const markAround = (
  mark: UnreadMark,
  lines: ReadonlyArray<ChatLine>,
  after: (line: ChatLine) => boolean,
): Option.Option<UnreadMark> => {
  const { seeking, ...rest } = mark
  // The other files of the message read are read too.
  const isRead = (line: ChatLine) =>
    line.id !== undefined && ownerOf(line.id) === seeking
  const read = lines.findIndex(line => line.id === seeking)
  const first = (read < 0 ? lines.filter(after) : lines.slice(read + 1)).find(
    line => !line.mine && line.id !== undefined && !isRead(line),
  )
  return first?.id === undefined
    ? Option.none()
    : Option.some({ ...rest, messageId: first.id, older: 0, opensHere: true })
}
