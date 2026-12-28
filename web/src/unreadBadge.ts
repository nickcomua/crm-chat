/*
 * How many messages are unread, as a row says it. A network that does not
 * count to the end (Discord, past one page of history or in a server's
 * channels) is not given a number it did not say: "100+", or a dot.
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
 * The mark of a row with something new in it and no number to say: a dot,
 * in every style. A badge without its number looks broken.
 */
export const unreadDot = <Message>(
  said: string,
  muted: boolean,
  h: Html.H<Message>,
) =>
  h.span
    .class('tg-unread-dot flex size-5 shrink-0 items-center justify-center')
    .attrs({ role: 'img', 'aria-label': said })
    .children(
      h.span.class(
        `size-2.5 rounded-full group-[.chat-row-selected]/row:bg-tg-selected-badge ${muted ? 'bg-tg-badge-muted' : 'bg-tg-primary'}`,
      ),
    )
