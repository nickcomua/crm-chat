/*
 * How many messages are unread, as a row says it. A network that does not
 * count to the end (Discord, past one page of history or in a server's
 * channels) is not given a number it did not say: "100+", or "New".
 */
import type { Html } from 'effect/ui/html'

import { t } from './words'

/** What the row's badge says: "" where only that there are some is known. */
export const unreadLabel = (unread: number, atLeast?: boolean): string =>
  atLeast !== true ? String(unread) : unread > 1 ? `${unread}+` : ''

/** The same for who does not see it. */
export const unreadSaid = (unread: number, atLeast?: boolean): string => {
  const label = unreadLabel(unread, atLeast)
  return label === ''
    ? t('Unread##messages')
    : t('{count} unread', { count: label })
}

/**
 * The badge of a row with something new in it and no number to say, or marked
 * unread by hand: a word, as a dot leaves one guessing. Shaped as the number's
 * badge in every style, and grey where the chat is muted.
 */
export const newBadge = <Message>(
  said: string,
  muted: boolean,
  h: Html.H<Message>,
) =>
  h.span
    .class(
      `tg-new-badge flex h-5 shrink-0 items-center justify-center whitespace-nowrap rounded-tg-badge px-1.5 text-[11px] font-medium group-[.chat-row-selected]/row:bg-tg-selected-badge group-[.chat-row-selected]/row:text-tg-selected-badge-text ${muted ? 'bg-tg-badge-muted text-tg-badge-text' : 'bg-tg-primary text-tg-primary-text'}`,
    )
    .attrs({ role: 'img', 'aria-label': said })
    .children(t('New##unread'))
