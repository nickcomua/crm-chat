import './spinner.css'

import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

export type SpinnerConfig = {
  readonly label?: string
  readonly isDecorative?: boolean
}

const graphic = <Message>(h: Html.H<Message>): View.Content<Message> =>
  h.svg
    .class('ui-spinner-graphic')
    .attrs({
      viewBox: '0 0 24 24',
      width: '1em',
      height: '1em',
      fill: 'none',
      'aria-hidden': 'true',
    })
    .children(
      h.circle.attrs({
        cx: '12',
        cy: '12',
        r: '9',
        stroke: 'currentColor',
        'stroke-width': '3',
        'stroke-linecap': 'round',
        'stroke-dasharray': '40 16',
      }),
    )

export const view = <Message>(
  config: SpinnerConfig,
  h: Html.H<Message>,
): View.Content<Message> => {
  const isDecorative = config.isDecorative ?? false
  if (isDecorative) {
    return h.span
      .class('ui-spinner')
      .attr('aria-hidden', 'true')
      .children(graphic(h))
  }
  const label = config.label ?? 'Loading'
  return h.span
    .class('ui-spinner')
    .attrs({
      role: 'status',
      'aria-live': 'polite',
      'aria-label': label,
    })
    .children(graphic(h))
}

export const demo = <Message>(h: Html.H<Message>): View.Content<Message> =>
  h.div
    .class('ui-spinner-demo')
    .children(
      view({}, h),
      view({ label: 'Sending' }, h),
      view({ isDecorative: true }, h),
    )
