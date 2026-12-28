import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Message } from './message'
import { SHAPE, TYPE } from './settingsParts'

/** The switch itself: what it stands in is what is pressed. */
export const lever = (on: boolean, h: Html.H<Message>) =>
  h.span
    .class(
      `tg-switch relative h-[1.375rem] w-[2.375rem] shrink-0 rounded-tg-switch ${on ? 'bg-tg-primary' : 'bg-tg-muted'}`,
    )
    .attr('aria-hidden', 'true')
    .children(
      h.span.class(
        `tg-switch-knob absolute top-[2px] size-[1.125rem] rounded-tg-switch bg-white shadow ${on ? 'right-[2px]' : 'left-[2px]'}`,
      ),
    )

/**
 * A setting that is on or off: all of the row is the switch. `icon` is for
 * rows of different things (a network's); `detail` is for what the name does
 * not say.
 */
export const switchRow = (
  icon: View.Input<Message>,
  label: string,
  detail: string,
  on: boolean,
  message: Message,
  h: Html.H<Message>,
) =>
  h.button
    .key(label)
    .class(`${SHAPE.row} cursor-pointer hover:bg-tg-hover`)
    .attrs({
      type: 'button',
      role: 'switch',
      'aria-checked': on ? 'true' : 'false',
      'aria-label': label,
      ...(detail === '' ? {} : { 'aria-description': detail }),
    })
    .on('click', message)
    .children(
      icon === null
        ? null
        : h.span
            .class(
              'flex size-6 shrink-0 items-center justify-center text-tg-muted',
            )
            .children(icon),
      h.span
        .class('min-w-0 flex-1')
        .children(
          h.span.class(`block break-words ${TYPE.row}`).children(label),
          detail === ''
            ? null
            : h.span.class(`block break-words ${TYPE.detail}`).children(detail),
        ),
      lever(on, h),
    )
