/*
 * How many messages are unread, as a row says it. A network that does not
 * count to the end (Discord, past one page of history or in a server's
 * channels) is not given a number it did not say: "100+", or no number.
 */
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
