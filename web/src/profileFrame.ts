/** The panel both kinds of profile are in, with the bar on top. */
import type { Html } from 'effect/ui/html'

import { backIcon, closeIcon } from './icons'
import type { Model } from './main'
import { Message } from './message'
import { SHAPE, TYPE } from './settingsParts'
import { leadsBack } from './who'
import { t } from './words'

// On a phone it is the screen; beside the list with no room for both it has
// the chat's place (shellView.ts hides the chat meanwhile); else it is beside
// the chat.
const PANEL = `tg-profile fixed inset-0 z-40 flex flex-col overflow-hidden md:max-lg:left-[calc(24.375rem+var(--tg-shell-pad))] lg:static lg:w-[22.5rem] lg:z-auto lg:my-4 lg:mr-4 lg:shrink-0 lg:rounded-tg-panel lg:shadow-tg-list ${SHAPE.ground}`

/** What is under the bar: cards on the ground, one under the other. */
export const PROFILE_PAGE =
  'flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto [&>*]:shrink-0'

/** The panel a profile is in, with its bar: Back where it leads anywhere. */
export const profileFrame = (model: Model, h: Html.H<Message>) => {
  const back = leadsBack(model)
  const cross = (message: Message) =>
    h.button
      .class(back ? `${SHAPE.round} ml-auto` : SHAPE.round)
      .attrs({ type: 'button', 'aria-label': t('Close profile') })
      .on('click', message)
      // Where it is over the chat, or in its place, this is the way back.
      .children(
        back
          ? closeIcon(h)
          : [
              h.span.class('flex lg:hidden').children(backIcon(h)),
              h.span.class('hidden lg:flex').children(closeIcon(h)),
            ],
      )
  return {
    panel: h.aside.class(PANEL).attrs({
      role: 'complementary',
      'aria-label': t('Profile'),
      'data-no-swipe': '',
    }),
    bar: h.div.class('flex shrink-0 items-center gap-1 px-2 py-1').children(
      back
        ? h.button
            .key('back')
            .class(SHAPE.round)
            .attrs({ type: 'button', 'aria-label': t('Back') })
            .on('click', Message.ClosedProfile())
            .children(backIcon(h))
        : cross(Message.ClosedProfile()),
      h.h2.class(`m-0 px-2 ${TYPE.title}`).children(t('Profile')),
      back ? cross(Message.ClosedProfiles()) : null,
    ),
  }
}
