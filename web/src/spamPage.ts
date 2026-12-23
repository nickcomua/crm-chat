/** What an account holds as spam (`reportSpam`), a page of its settings. */
import * as Option from 'effect/Option'
import type { Html } from 'effect/ui/html'

import type { AccountPanel } from './accountPanelSchema'
import { Message } from './message'
import { panelButton, panelHint, panelLoading } from './panelParts'
import { t } from './words'

export const spamPage = (panel: AccountPanel, h: Html.H<Message>) => {
  const chats = Option.getOrUndefined(panel.spam)
  if (chats === undefined) {
    return panel.busy ? panelLoading(h) : null
  }
  return h.div
    .key('spam')
    .class('flex flex-col gap-2')
    .children(
      chats.length === 0
        ? panelHint(t('Nothing is held as spam.'), h)
        : panelHint(
            t(
              '“Not spam” puts a chat back in the chat list. Whoever is in it can write to you again.',
            ),
            h,
          ),
      h.ul
        .class('m-0 list-none p-0')
        .attrs({ 'aria-label': t('Spam') })
        .children(
          chats.map(chat =>
            h.li
              .key(chat.id)
              .class('flex items-center gap-2')
              .children(
                h.div
                  .class('min-w-0 flex-1')
                  .children(
                    h.div
                      .class('truncate text-[15px] font-medium')
                      .children(chat.title),
                    h.div
                      .class('truncate text-[13px] text-tg-muted')
                      .children(chat.text),
                  ),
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
              ),
          ),
        ),
    )
}
