/** What else can be done on a login's page: the other ways in, and where
 *  else to go. Rows that lead on, as in the settings, in a card of their
 *  own under the page's one main button. */
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Message } from './message'
import { navRow } from './settingsParts'

type H = Html.H<Message>

export type LoginWay = {
  readonly icon: View.Input<Message>
  readonly title: string
  readonly message: Message
}

/** `key` names the step they are of: a row just pressed must not become the
 *  next step's row in its place, and keep the focus from its field. */
export const loginWays = (
  key: string,
  ways: ReadonlyArray<LoginWay>,
  disabled: boolean,
  h: H,
) =>
  ways.length === 0
    ? null
    : h.div
        .key(`ways-${key}`)
        .class(
          'tg-login-ways w-full divide-y divide-tg-border overflow-hidden rounded-tg-card border border-tg-border text-tg-text',
        )
        .children(ways.map(way => navRow({ ...way, disabled }, h)))
