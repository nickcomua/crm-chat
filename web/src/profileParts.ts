/** What a profile is made of: cards of rows, as the settings have them
 *  (settingsParts.ts), and lines of what is known, each with its name. */
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Message } from './message'
import { TYPE, settingsGroup } from './settingsParts'

type H = Html.H<Message>
type Row = View.Input<Message>

/** Rows in one card; none, when there is no row for it. */
export const profileGroup = (
  group: {
    readonly key: string
    readonly class?: string
    readonly title?: string
    readonly hint?: Row
  },
  rows: ReadonlyArray<Row>,
  h: H,
) => {
  const shown = rows.filter(
    row => row !== null && row !== undefined && row !== false,
  )
  return shown.length === 0
    ? null
    : h.div
        .key(group.key)
        .class(`px-3 ${group.class ?? ''}`)
        .children(
          settingsGroup(
            { ...group, plain: true },
            shown.flatMap(row => row),
            h,
          ),
        )
}

/** Something known, with what it is under it. */
export const factRow = (label: string, value: ReadonlyArray<Row>, h: H) =>
  h.div
    .key(label)
    .class('px-4 py-2')
    .children(
      h.div
        .class(
          `${TYPE.row} whitespace-pre-wrap text-tg-text [overflow-wrap:anywhere]`,
        )
        .children(...value),
      h.div.class(TYPE.detail).children(label),
    )

/** A button under the name. */
export const headButton = `min-h-11 cursor-pointer rounded-tg-button border-0 bg-tg-panel px-4 py-1 text-[14px] font-medium hover:bg-tg-hover disabled:opacity-50 ${TYPE.accent}`
