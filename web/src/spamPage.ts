/** What an account holds as spam (`reportSpam`), a page of its settings. */
import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import type { AccountPanel } from './accountPanelSchema'
import { Message } from './message'
import { panelButton, panelLoading } from './panelParts'
import {
  emptyRow,
  settingsGroup,
  settingsPage,
  thingRow,
} from './settingsParts'
import { t } from './words'

export const spamPage = (panel: AccountPanel, h: Html.H<Message>) => {
  const chats = Option.getOrUndefined(panel.spam)
  if (chats === undefined) {
    return panel.busy ? panelLoading(h) : null
  }
  return settingsPage(
    'spam',
    settingsGroup(
      chats.length === 0
        ? {}
        : {
            list: t('Spam'),
            hint: t(
              '“Not spam” puts a chat back in the chat list. Whoever is in it can write to you again.',
            ),
          },
      chats.length === 0
        ? emptyRow(t('Nothing is held as spam.'), h)
        : chats.map(chat =>
            thingRow(
              { key: chat.id, title: chat.title, details: [chat.text] },
              panelButton(
                t('Not spam'),
                Message.AskedAccountCall({
                  command: 'not_spam',
                  args: { chatId: chat.id },
                  questions: [],
                  act: '',
                }),
                panel.busy,
                h,
                t('{chat} is not spam', { chat: chat.title }),
              ),
              h,
            ),
          ),
      h,
    ),
    h,
  )
}
