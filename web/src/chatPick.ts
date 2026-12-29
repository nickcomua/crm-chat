/**
 * The list that chats are picked from, one with a tap or several with their
 * ticks: for sending messages on (forward.ts), for what another app shares
 * (shareIn.ts) and for the chats in Android's share sheet (shareTargets.ts).
 */
import type { Html } from 'effect/ui/html'

import { isTitled } from './contactBook'
import type { Chat } from './generated/core'
import { checkIcon, networkIcon } from './icons'
import type { Model } from './main'
import { avatar } from './mediaView'
import type { Message } from './message'
import { networkName, showsBadges } from './networks'
import { byOrder } from './overlays'
import { emojiText } from './richText'
import { t } from './words'

type H = Html.H<Message>
type Account = Model['accounts'][number]

/** Rows drawn at most: a search finds the rest. */
const MOST_ROWS = 200

/** Every account's chats that may be picked and fit what is typed: Saved
 *  Messages first, as in Telegram's picker, then as the chat list goes. */
export const pickable = (
  model: Model,
  query: string,
  may: (chat: Chat) => boolean,
): ReadonlyArray<{ readonly account: Account; readonly chat: Chat }> => {
  const needle = query.trim().toLowerCase()
  const order = byOrder(model)
  const saved = (chat: Chat) => Number(chat.kind === 'Saved')
  return model.accounts
    .flatMap(account => account.chats.map(chat => ({ account, chat })))
    .filter(
      ({ account, chat }) =>
        may(chat) &&
        (needle === '' ||
          isTitled(model, chat, needle) ||
          networkName[account.network].toLowerCase() === needle),
    )
    .sort((a, b) => order(a.chat, b.chat))
    .sort((a, b) => saved(b.chat) - saved(a.chat))
    .slice(0, MOST_ROWS)
}

/** The search field over the list. */
export const pickSearch = (
  query: string,
  label: string,
  typed: (value: string) => Message,
  h: H,
) =>
  h.input
    .key('search')
    .class(
      'mx-3 my-2 rounded-tg-search border-2 border-transparent bg-tg-hover px-4 py-[0.4rem] text-[15px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary pointer-coarse:text-[16px]',
    )
    .attrs({
      type: 'search',
      placeholder: t('Search'),
      'aria-label': label,
    })
    .value(query)
    .on('input', ({ value }) => typed(value))

/** A chat's picture, name and network, as its row in the list. */
export const chatFace = (model: Model, account: Account, chat: Chat, h: H) => {
  // Accounts of one network are told apart by their names.
  const where =
    model.accounts.filter(known => known.network === account.network).length > 1
      ? `${networkName[account.network]} · ${account.title}`
      : networkName[account.network]
  return [
    avatar(model, chat, 'size-10 text-sm', h),
    h.span
      .class('flex min-w-0 flex-col')
      .children(
        h.span
          .class('truncate text-[15px] font-medium')
          .children(...emojiText(chat.title, h)),
        showsBadges(model.accounts)
          ? h.span
              .class(
                'flex items-center gap-1 truncate text-[13px] text-tg-muted',
              )
              .children(
                networkIcon(h, account.network, 'size-3.5 shrink-0'),
                where,
              )
          : null,
      ),
  ]
}

export const pickList = (
  model: Model,
  shown: ReturnType<typeof pickable>,
  picks: {
    readonly picked: ReadonlyArray<string>
    /** What a tap does while none is picked; left out, it picks. */
    readonly choose?: {
      readonly label: (title: string) => string
      readonly message: (chatId: string) => Message
    }
    readonly toggle: (chatId: string) => Message
  },
  h: H,
) => {
  const choose = picks.picked.length > 0 ? undefined : picks.choose
  return h.ul
    .key('chats')
    .class('m-0 min-h-0 flex-1 list-none overflow-y-auto p-0 px-1.5 pb-2')
    .children(
      ...(shown.length === 0
        ? [
            h.li
              .class('px-3 py-6 text-center text-[14px] text-tg-muted')
              .children(t('No chats')),
          ]
        : shown.map(({ account, chat }) => {
            const on = picks.picked.includes(chat.id)
            return h.li
              .key(chat.id)
              .class('flex items-center rounded-tg-row hover:bg-tg-hover')
              .attr('data-network', account.network)
              .children(
                h.button
                  .class(
                    'flex min-w-0 flex-1 cursor-pointer items-center gap-3 border-0 bg-transparent py-2 pl-2.5 text-left text-tg-text',
                  )
                  .attrs({
                    type: 'button',
                    'aria-label':
                      choose?.label(chat.title) ??
                      t('Pick {chat}', { chat: chat.title }),
                  })
                  .on(
                    'click',
                    choose?.message(chat.id) ?? picks.toggle(chat.id),
                  )
                  .children(...chatFace(model, account, chat, h)),
                h.button
                  .class(
                    'flex size-11 shrink-0 cursor-pointer items-center justify-center border-0 bg-transparent p-0',
                  )
                  .attrs({
                    type: 'button',
                    role: 'checkbox',
                    'aria-checked': on ? 'true' : 'false',
                    'aria-label': t('Select {chat}', { chat: chat.title }),
                  })
                  .on('click', picks.toggle(chat.id))
                  .children(
                    h.span
                      .class(
                        `flex size-[1.35rem] items-center justify-center rounded-tg-tick border-2 ${
                          on
                            ? 'border-tg-primary bg-tg-primary text-tg-primary-text'
                            : 'border-tg-muted text-transparent'
                        }`,
                      )
                      .children(checkIcon(h)),
                  ),
              )
          })),
    )
}
