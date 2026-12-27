/** The panel both kinds of profile are in, with the bar on top. */
import type { Html } from 'effect/ui/html'

import { backIcon, closeIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { leadsBack } from './who'
import { t } from './words'

const PANEL =
  'tg-profile fixed inset-0 z-40 flex flex-col overflow-hidden bg-tg-card lg:static lg:z-auto lg:w-[22.5rem] lg:shrink-0 lg:border-l lg:border-tg-border'
const ROUND =
  'flex size-10 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover'

/** The panel a profile is in, with its bar: Back where it leads anywhere. */
export const profileFrame = (model: Model, h: Html.H<Message>) => {
  const back = leadsBack(model)
  const cross = (message: Message) =>
    h.button
      .class(back ? `${ROUND} ml-auto` : ROUND)
      .attrs({ type: 'button', 'aria-label': t('Close profile') })
      .on('click', message)
      .children(closeIcon(h))
  return {
    panel: h.aside.class(PANEL).attrs({
      role: 'complementary',
      'aria-label': t('Profile'),
      'data-no-swipe': '',
    }),
    bar: h.div.class('flex shrink-0 items-center gap-2 px-2 py-2').children(
      back
        ? h.button
            .key('back')
            .class(ROUND)
            .attrs({ type: 'button', 'aria-label': t('Back') })
            .on('click', Message.ClosedProfile())
            .children(backIcon(h))
        : cross(Message.ClosedProfile()),
      h.span.class('text-[17px] font-semibold').children(t('Profile')),
      back ? cross(Message.ClosedProfiles()) : null,
    ),
  }
}
