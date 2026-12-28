/**
 * The choice of a style (looks.ts), each with a small sample of a chat in
 * it: the same classes the chat itself is made of, so it cannot differ.
 */
import type { Html } from 'effect/ui/html'

import { bubbleClass } from './bubble'
import { lookOf, sampleStyle } from './look'
import { STYLES, knownStyle } from './looks'
import type { Model } from './main'
import { Message } from './message'
import { t } from './words'

type H = Html.H<Message>

/** One line of the sample. A `span` in a `label`: no block may be there. */
const line = (
  text: string,
  mine: boolean,
  place: { readonly first?: boolean; readonly last?: boolean },
  h: H,
) =>
  h.span
    .class(
      `tg-line flex ${mine ? 'justify-end' : 'justify-start'} ${place.last === true ? 'pb-(--tg-run-gap)' : 'pb-(--tg-line-gap)'}`,
    )
    .children(
      h.span
        .class(
          bubbleClass(mine, place.last === true, 'text', place).replace(
            'tg-bubble ',
            'block ',
          ),
        )
        .children(
          text,
          h.span
            .class(
              'bubble-time float-right mt-[0.45rem] ml-[0.6rem] text-[11px] leading-none text-tg-bubble-meta',
            )
            .children('10:24'),
        ),
    )

const FIRST_LAST = { first: true, last: true }

/** Set in its own letters once it is chosen; until then none are fetched. */
const sample = (model: Model, id: string, chosen: boolean, h: H) =>
  h.span
    .class(
      `tg-style-sample ${chosen ? '' : 'tg-sample-plain '}block min-h-40 shrink-0 overflow-hidden rounded-[0.5rem] ${model.theme === 'Night' ? 'theme-night' : 'theme-day'}`,
    )
    .attrs({
      'data-style': id,
      'aria-hidden': 'true',
      // Its own size of text, so that a large one still shows a chat.
      style: `--tg-text-size: 16px; ${sampleStyle(model, id)}`,
    })
    .children(
      h.span
        .class('block [zoom:0.7]')
        .children(
          h.span
            .class(
              'tg-header flex h-14 items-center gap-2 bg-tg-panel px-3 text-tg-text shadow-tg-edge',
            )
            .children(
              h.span
                .class(
                  'tg-avatar flex size-9 shrink-0 items-center justify-center rounded-tg-avatar bg-tg-tint-person text-[15px] text-white',
                )
                .children(t('Mira').slice(0, 1)),
              h.span
                .class('tg-row-title min-w-0 flex-1 truncate font-medium')
                .children(t('Mira')),
              h.span
                .class(
                  'flex h-5 min-w-5 items-center justify-center rounded-tg-badge bg-tg-primary px-1.5 text-[11px] font-medium text-tg-primary-text',
                )
                .children('2'),
            ),
          h.span
            .class('block px-3 pt-3')
            .children(
              line(t('Tea at seven?'), false, FIRST_LAST, h),
              line(t('Yes!'), true, { first: true }, h),
              line(t('With cake.'), true, { last: true }, h),
            ),
        ),
    )

/** The styles as cards; the arrow keys go through them, as through radios. */
export const stylePicker = (model: Model, h: H) => {
  const chosen = knownStyle(lookOf(model.settings).style)
  return h.div
    .key('style')
    .class(
      'grid grid-cols-[repeat(auto-fill,minmax(min(100%,9.5rem),1fr))] gap-3 py-1',
    )
    .attrs({ role: 'radiogroup', 'aria-label': t('Style') })
    .children(
      ...Object.entries(STYLES).map(([id, { name, about }]) =>
        h.label
          .key(id)
          .class(
            `tg-style-card row-span-3 grid cursor-pointer grid-rows-subgrid gap-y-1.5 rounded-tg-card border-2 p-1.5 has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-tg-primary ${
              id === chosen
                ? 'border-tg-primary'
                : 'border-tg-border hover:bg-tg-hover'
            }`,
          )
          .children(
            h.input
              .class('sr-only')
              .attrs({
                type: 'radio',
                name: 'app-style',
                value: id,
                'aria-label': `${t(name)}. ${t(about)}`,
              })
              .prop('checked', id === chosen)
              .on('change', () =>
                Message.ChoseLook({ what: 'style', value: id }),
              ),
            sample(model, id, id === chosen, h),
            h.span
              .class('px-1 text-[15px] font-semibold text-tg-text')
              .children(t(name)),
            h.span
              .class('px-1 pb-0.5 text-[12.5px] leading-[1.3] text-tg-muted')
              .children(t(about)),
          ),
      ),
    )
}
