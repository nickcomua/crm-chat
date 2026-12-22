/** For the tests of what stays on the screen when rows move (`rowKeys`). */
import { Virtualizer } from 'effect/ui'

export interface Rows {
  readonly ids: ReadonlyArray<string>
  readonly keys: ReadonlyArray<string>
}

const ROW = 72
/** Rows the list's viewport shows. */
const SHOWN = 5

/**
 * The rows on the screen once `was` became `now`, by the virtual list's own
 * arithmetic, with the list scrolled down by `rows` rows before it.
 */
export const shownAfter = (
  was: Rows,
  now: Rows,
  rows: number,
): ReadonlyArray<string> => {
  const props = { itemSize: ROW, keys: was.keys }
  const { model } = Virtualizer.update(
    Virtualizer.init(props),
    props,
    Virtualizer.Message.MovedViewport({
      start: rows * ROW,
      height: SHOWN * ROW,
      // The row at the top of the screen, which the list keeps there.
      anchor: { index: rows, key: was.keys[rows] ?? null, offset: 0 },
      atStart: rows === 0,
      atEnd: false,
      overflowing: true,
      length: was.ids.length * ROW,
      scrolled: null,
    }),
  )
  const plan = Virtualizer.plan(model, { itemSize: ROW, keys: now.keys })
  const first = (plan.first?.start ?? 0) / ROW
  return now.ids.slice(first, first + SHOWN)
}
