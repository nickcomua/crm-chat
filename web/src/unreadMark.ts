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
  // The thread opens at the line, and stays there until its end shows.
  opensHere: Schema.Boolean,
  // The last message read, while the history around it is on its way: the
  // unread ones begin before the newest page.
  seeking: Schema.optional(Schema.String),
})
export type UnreadMark = typeof UnreadMark.Type

/** The line of a chat being opened with `unread` messages. */
export const markOf = (
  chatId: string,
  unread: number,
): Option.Option<UnreadMark> =>
  unread > 0
    ? Option.some({ chatId, older: unread, opensHere: true })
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
  const first = theirs.at(-mark.older)
  return first?.id === undefined
    ? { ...mark, older: mark.older - theirs.length, opensHere: false }
    : { ...mark, messageId: first.id, older: 0 }
}

/** What to load the history around, when the first page has no place for the
 *  line: the last message read, asked for once. */
export const readBefore = (
  mark: UnreadMark,
  lastRead: string | undefined,
): string | undefined =>
  mark.messageId !== undefined ||
  mark.older <= 0 ||
  lastRead === undefined ||
  lastRead === '' ||
  lastRead === '0'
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
  const read = lines.findIndex(line => line.id === seeking)
  const first = (read < 0 ? lines.filter(after) : lines.slice(read + 1)).find(
    line => !line.mine && line.id !== undefined,
  )
  return first?.id === undefined
    ? Option.none()
    : Option.some({ ...rest, messageId: first.id, older: 0, opensHere: true })
}
