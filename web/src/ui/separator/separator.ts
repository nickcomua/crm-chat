import './separator.css'

import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'
import { Separator } from 'effect/ui/kit'

export type SeparatorOrientation = 'horizontal' | 'vertical'

export type SeparatorConfig = {
  readonly orientation?: SeparatorOrientation
  readonly isDecorative?: boolean
}

export const view = <Message>(
  config: SeparatorConfig,
  h: Html.H<Message>,
): View.Content<Message> => {
  const orientation = config.orientation ?? 'horizontal'
  const isDecorative = config.isDecorative ?? true
  return Separator(h, {
    props: { orientation },
  })
    .class('ui-separator')
    .attrs(isDecorative ? { role: 'none', 'aria-hidden': 'true' } : {})
}

export const demo = <Message>(h: Html.H<Message>): View.Content<Message> =>
  h.div
    .class('ui-separator-demo')
    .children(
      h.span.children('Chats'),
      view({ orientation: 'horizontal', isDecorative: true }, h),
      h.div
        .class('ui-separator-row')
        .children(
          h.span.children('All'),
          view({ orientation: 'vertical', isDecorative: false }, h),
          h.span.children('Unread'),
        ),
    )
