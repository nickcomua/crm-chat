/** The timer an account's new chats start with (`newChatTimer`). */
import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import type { AccountPanel } from './accountPanelSchema'
import { timerLabel } from './dates'
import type { Model } from './main'
import { Message } from './message'
import { autoDeleteTimes } from './networks'
import { panelLoading } from './panelParts'
import { pickRow, settingsGroup, settingsPage } from './settingsParts'
import { t } from './words'

export const newChatsPage = (
  model: Model,
  panel: AccountPanel,
  h: Html.H<Message>,
) => {
  const timer = Option.getOrUndefined(panel.newChatTimer)
  const account = model.accounts.find(({ id }) => id === panel.accountId)
  if (timer === undefined || account === undefined) {
    return panel.busy ? panelLoading(h) : null
  }
  const times = autoDeleteTimes(account.network, model.reportedFeatures)
  return settingsPage(
    'newChats',
    settingsGroup(
      {
        hint: t(
          'For chats that begin from now on, for everyone in them. This app keeps what it received.',
        ),
      },
      pickRow(
        {
          label: t('Delete messages after'),
          value: String(timer),
          // One set elsewhere may be none of the usual ones.
          options: [...new Set([...times, timer])].map(seconds => [
            String(seconds),
            timerLabel(seconds),
          ]),
          disabled: panel.busy,
        },
        value =>
          Message.AskedAccountCall({
            command: 'set_new_chat_timer',
            args: { seconds: Number(value) },
            questions: [],
            act: '',
          }),
        h,
      ),
      h,
    ),
    h,
  )
}
