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
 * newest message, and the line is met on the way up.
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
