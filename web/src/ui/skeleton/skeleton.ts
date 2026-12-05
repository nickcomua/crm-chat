import './skeleton.css'

import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

export type SkeletonShape = 'text' | 'circle'

export type SkeletonConfig = {
  readonly label?: string
  readonly width?: string
  readonly height?: string
  readonly shape?: SkeletonShape
}

export const view = <Message>(
  config: SkeletonConfig,
  h: Html.H<Message>,
): View.Content<Message> => {
  const width = config.width ?? '100%'
  const height = config.height ?? '1rem'
  const shape = config.shape ?? 'text'
  const label = config.label
  return h.div
    .class('ui-skeleton')
    .style({ width, height })
    .attrs(
      label === undefined
        ? {
            'data-shape': shape,
            'aria-hidden': 'true',
          }
        : {
            'data-shape': shape,
            role: 'status',
            'aria-busy': 'true',
            'aria-label': label,
          },
    )
}

export const demo = <Message>(h: Html.H<Message>): View.Content<Message> =>
  h.div
    .class('ui-skeleton-demo')
    .attrs({
      role: 'region',
      'aria-label': 'Loading chats',
      'aria-busy': 'true',
    })
    .children(
      view({ shape: 'circle', width: '2.5rem', height: '2.5rem' }, h),
      view({ width: '60%', height: '0.875rem' }, h),
      view({ label: 'Loading messages', width: '100%', height: '3rem' }, h),
    )
