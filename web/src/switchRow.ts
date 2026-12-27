import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Message } from './message'

/** A setting that is on or off: an icon, its name, what it does. */
export const switchRow = (
  icon: View.Input<Message>,
  label: string,
  detail: string,
  on: boolean,
  message: Message,
  h: Html.H<Message>,
) =>
  h.button
    .class(
      'flex w-full cursor-pointer items-center gap-4 rounded-tg-row border-0 bg-transparent px-3 py-2.5 text-left text-tg-text hover:bg-tg-hover',
    )
    .attrs({
      type: 'button',
      role: 'switch',
      'aria-checked': on ? 'true' : 'false',
      'aria-label': label,
    })
    .on('click', message)
    .children(
      h.span.class('flex shrink-0 text-tg-muted').children(icon),
      h.span
        .class('min-w-0 flex-1')
        .children(
          h.span.class('block text-[15px] font-medium').children(label),
          h.span.class('block text-[13px] text-tg-muted').children(detail),
        ),
      h.span
        .class(
          `tg-switch relative h-[1.25rem] w-[2.2rem] shrink-0 rounded-tg-switch transition-colors ${on ? 'bg-tg-primary' : 'bg-tg-badge-muted'}`,
        )
        .attr('aria-hidden', 'true')
        .children(
          h.span.class(
            `tg-switch-knob absolute top-[2px] size-4 rounded-tg-switch bg-white shadow transition-[left] ${on ? 'left-[1.05rem]' : 'left-[2px]'}`,
          ),
        ),
    )
