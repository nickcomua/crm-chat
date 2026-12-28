/** A list with nothing in it: a sign of what would be here, and how it comes. */
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Message } from './message'

export const emptyState = (
  empty: {
    readonly icon: View.Input<Message>
    readonly title: string
    /** How something gets here, where the title does not say. */
    readonly hint?: string
    readonly key?: string
    /** Several in one dialog, one under the other. */
    readonly small?: boolean
  },
  h: Html.H<Message>,
) =>
  h.div
    .key(empty.key ?? 'none')
    .class(
      `flex shrink-0 flex-col items-center gap-2 px-4 text-center ${empty.small === true ? 'py-4' : 'py-8'}`,
    )
    .children(
      h.span
        .class(
          'flex size-14 items-center justify-center rounded-tg-round bg-tg-hover text-tg-muted [&_svg]:size-7',
        )
        .attr('aria-hidden', 'true')
        .children(empty.icon),
      h.p
        .class('m-0 max-w-[20rem] text-[15px] break-words text-tg-text')
        .attr('role', 'status')
        .children(empty.title),
      empty.hint === undefined
        ? null
        : h.p
            .class('m-0 max-w-[20rem] text-[14px] break-words text-tg-muted')
            .children(empty.hint),
    )
