// A chat of an account its network logged out: nothing can be sent, so the
// composer makes way for that word and the way back in.

import type { Html } from 'effect/ui/html'

import type { Model } from './main'
import { Message } from './message'
import { accountOfChat } from './networks'
import { t } from './words'

/** The account of a chat, where its login is over. */
export const loginOver = (model: Model, chatId: string) => {
  const account = accountOfChat(model.accounts, chatId)
  return account !== undefined &&
    !model.fixturePreview &&
    model.connection[account.id] === 'LoggedOut'
    ? account
    : undefined
}

/** What stands in the composer's place there. */
export const loginOverBar = (
  model: Model,
  chatId: string,
  h: Html.H<Message>,
) => {
  const account = loginOver(model, chatId)
  return account === undefined
    ? null
    : h.div
        .class(
          'tg-closed-chat flex min-w-0 flex-1 flex-wrap items-center justify-center gap-x-3 gap-y-1 px-4 py-2 text-center text-[14px] text-tg-muted',
        )
        .attrs({ role: 'note' })
        .children(
          h.span.children(
            t('This account is logged out, so nothing can be sent from it.'),
          ),
          h.button
            .class(
              'cursor-pointer rounded-tg-button border-0 bg-transparent px-2 py-1 text-[15px] font-semibold text-tg-primary hover:bg-tg-hover',
            )
            .attrs({ type: 'button' })
            .on('click', Message.ClickedAccountLogin({ accountId: account.id }))
            .children(t('Log in again')),
        )
}
