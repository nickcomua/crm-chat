/*
 * The row of a message whose id changed. A message on its way has an id of
 * the page's or the client's own, and the network's once it is there. Its
 * row stays the one it had: a row under another key is another element, and
 * a video in it would go black and open anew.
 */
import * as Schema from 'effect/Schema'

/** Messages (`id`) that keep the row they had under an earlier id. */
export const MessageRow = Schema.Struct({
  id: Schema.String,
  row: Schema.String,
})
export type MessageRow = typeof MessageRow.Type

/** The newest that are known: older ones are off the screen. */
const MOST = 200

/** The key of a message's row. */
export const rowOf = (rows: ReadonlyArray<MessageRow>, id: string): string =>
  rows.find(item => item.id === id)?.row ?? id

/** `oldId`'s row is now that of `id`. */
export const movedRow = (
  rows: ReadonlyArray<MessageRow>,
  oldId: string,
  id: string,
): ReadonlyArray<MessageRow> =>
  id === oldId || rows.some(item => item.id === id)
    ? rows
    : [...rows, { id, row: rowOf(rows, oldId) }].slice(-MOST)
