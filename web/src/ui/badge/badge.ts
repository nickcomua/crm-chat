import './badge.css'

import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

export type BadgeVariant = 'default' | 'secondary' | 'destructive' | 'outline'

export type BadgeConfig = {
  readonly label: string
  readonly variant?: BadgeVariant
  readonly name?: string
  readonly isLive?: boolean
}

export const view = <Message>(
  config: BadgeConfig,
  h: Html.H<Message>,
): View.Content<Message> => {
  const variant = config.variant ?? 'default'
  const isLive = config.isLive ?? false
  return h.span
    .class('ui-badge')
    .attrs({
      'data-variant': variant,
      role: isLive ? 'status' : undefined,
      'aria-live': isLive ? 'polite' : undefined,
      'aria-label': config.name,
    })
    .children(config.label)
}

export const demo = <Message>(h: Html.H<Message>): View.Content<Message> =>
  h.div
    .class('ui-badge-demo')
    .children(
      view({ label: 'Online', variant: 'default' }, h),
      view({ label: 'Muted', variant: 'secondary' }, h),
      view({ label: 'Failed', variant: 'destructive' }, h),
      view({ label: 'Draft', variant: 'outline' }, h),
      view(
        { label: '3', name: '3 unread', variant: 'default', isLive: true },
        h,
      ),
    )
