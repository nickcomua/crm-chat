/** A list with nothing in it: a sign of what would be here, how it comes,
 *  and, where there is one plain way to it, the button. */
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Message } from './message'

/** The look of an empty list's button, or of a file field's label there. */
export const EMPTY_ACTION =
  'mt-2 inline-flex min-h-11 cursor-pointer items-center justify-center gap-2 rounded-tg-button-lg border-0 bg-tg-primary px-5 py-2 text-[15px] font-semibold case-tg-action tracking-tg-action text-tg-primary-text disabled:cursor-default disabled:opacity-50 has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-tg-primary'

export const emptyButton = (
  label: string,
  message: Message,
  h: Html.H<Message>,
  disabled = false,
) =>
  h.button
    .class(EMPTY_ACTION)
    .attrs({ type: 'button' })
    .disabled(disabled)
    .on('click', message)
    .children(label)

export const emptyState = (
  empty: {
    readonly icon: View.Input<Message>
    readonly title: string
    /** How something gets here, where the title does not say. */
    readonly hint?: string
    /** What fills it (`EMPTY_ACTION`): it is not elsewhere on the page. */
    readonly action?: View.Input<Message>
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
      empty.action ?? null,
    )
