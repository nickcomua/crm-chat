/**
 * The keys a virtual list knows its rows by, where rows move: those of the
 * chat list and of a forum's topics, the newest first. The list keeps the
 * topmost row on the screen where it is, found again by its key, so the keys
 * say what stays put:
 *
 * - The first row's key is the place's, whichever row has it: while it
 *   shows, the list is at its top and stays there, and a row that moves up
 *   comes into view.
 * - Any other row's is its `id` and what it is `sortedBy`: the rows on the
 *   screen stay when others come before them, and a row that itself moves
 *   away does not take the list along.
 */
export const rowKeys = <Row extends { readonly id: string | number }>(
  rows: ReadonlyArray<Row>,
  sortedBy: (row: Row) => ReadonlyArray<string | number | boolean | undefined>,
): ReadonlyArray<string> =>
  rows.map((row, index) =>
    index === 0 ? 'first' : [row.id, ...sortedBy(row)].join(' '),
  )
