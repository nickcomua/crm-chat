/** "Not answered yet" over a network's chats, its list, and the settings of
 *  which chats are shown and notify (shownChat.ts). */
import type { Html } from 'effect/ui/html'

import { shownText } from './chatFace'
import { contactNameOf } from './contactBook'
import { cutLabel } from './contactParts'
import { canDeleteChat } from './deleteChat'
import { DIALOG } from './dialogParts'
import { shownAccounts } from './duplicates'
import { emptyState } from './emptyParts'
import type { Network } from './generated/core'
import { chatIcon } from './icons'
import type { Model } from './main'
import { avatar } from './mediaView'
import { Message } from './message'
import { namesakeAccount } from './namesakes'
import { accountOfChat, can, networkName, networksOf } from './networks'
import { emojiText } from './richText'
import { settingsGroup } from './settingsParts'
import { notAnswered, rulesOf, setsAside, shownMessage } from './shownChat'
import { ShownMessage } from './shownChatState'
import { switchRow } from './switchRow'
import { t } from './words'

type H = Html.H<Message>

/** The network a tab stands for: its own, or the only one there is. */
export const networkShown = (
  model: Model,
  tab: Network | undefined,
): Network | undefined => {
  const networks = networksOf(model.accounts)
  return tab ?? (networks.length === 1 ? networks[0] : undefined)
}

const rowClass =
  'mx-2 flex w-[calc(100%-1rem)] cursor-pointer items-center gap-3 rounded-tg-row border-0 bg-transparent px-3 py-2 text-left text-[15px] text-tg-muted hover:bg-tg-hover'

/** The one quiet row, while anybody waits there. */
export const notAnsweredButton = (
  model: Model,
  network: Network | undefined,
  h: H,
) => {
  const count = network === undefined ? 0 : notAnswered(model, network).length
  return network === undefined || count === 0
    ? null
    : h.button
        .key('not-answered')
        .class(`tg-not-answered ${rowClass}`)
        .attrs({ type: 'button' })
        .on('click', shownMessage(ShownMessage.ClickedNotAnswered({ network })))
        .children(t('Not answered yet · {count}', { count: String(count) }))
}

/** Those chats in place of the list: each opens, to be answered; or is
 *  deleted, or shown among the chats for good. */
export const notAnsweredList = (model: Model, network: Network, h: H) => {
  const faces = notAnswered(model, network)
  return h.div
    .key('not-answered-list')
    .class('tg-not-answered-list min-h-0 flex-1 overflow-y-auto px-2 py-2')
    .attrs({ role: 'region', 'aria-label': t('Not answered yet') })
    .children(
      h.div.class('flex items-center gap-2 px-1 pb-2').children(
        h.button
          .class(
            'flex size-10 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-[20px] text-tg-muted hover:bg-tg-hover',
          )
          .attrs({ type: 'button', 'aria-label': t('Back to chats') })
          .on(
            'click',
            shownMessage(ShownMessage.ClickedNotAnswered({ network: '' })),
          )
          .children('←'),
        h.h2.class(DIALOG.title).children(t('Not answered yet')),
      ),
      h.p
        .class('m-0 px-3 pb-2 text-[13px] text-tg-muted')
        .children(
          t(
            'People you never answered. They do not notify, and are not told anything. Answer one, and the chat is among the others.',
          ),
        ),
      h.ul.class('m-0 list-none p-0').children(
        faces.map(face => {
          const chat = accountOfChat(model.accounts, face.id)?.chats.find(
            one => one.id === face.id,
          )
          const title =
            contactNameOf(model, face.id) ?? face.title ?? chat?.title ?? ''
          // They may have written to two of one's own accounts.
          const account = namesakeAccount(
            model.accounts,
            () => shownAccounts(model),
            face.id,
          )
          return h.li
            .key(face.id)
            .class('rounded-tg-row')
            .children(
              h.button
                .class(
                  'flex w-full cursor-pointer items-center gap-3 rounded-tg-row border-0 bg-transparent px-3 py-2 text-left hover:bg-tg-hover',
                )
                .attrs({ type: 'button' })
                .on('click', Message.ClickedChat({ id: face.id }))
                .children(
                  chat === undefined
                    ? null
                    : avatar(model, chat, 'size-12 text-[18px]', h),
                  h.span.class('min-w-0 flex-1').children(
                    h.span
                      .class(
                        'block truncate text-[15px] font-medium text-tg-text',
                      )
                      .children(...emojiText(title, h)),
                    account === undefined
                      ? null
                      : h.span
                          .class(
                            'tg-not-answered-account flex min-w-0 text-[13px] text-tg-muted',
                          )
                          .children(
                            cutLabel(t('To {account}', { account }), h),
                          ),
                    h.span
                      .class(
                        'line-clamp-2 text-[14px] wrap-anywhere text-tg-muted',
                      )
                      .children(
                        ...emojiText(
                          shownText({
                            text: face.preview,
                            label: face.label,
                          }),
                          h,
                        ),
                      ),
                  ),
                ),
              h.div.class('ml-14 flex flex-wrap pb-1').children(
                h.button
                  .class(DIALOG.button)
                  .attrs({
                    type: 'button',
                    'aria-label': t('Show {title} in chats', { title }),
                  })
                  .on(
                    'click',
                    shownMessage(
                      ShownMessage.ClickedShowInChats({ chatId: face.id }),
                    ),
                  )
                  .children(t('Show in chats')),
                chat === undefined || !canDeleteChat(model, chat)
                  ? null
                  : h.button
                      .class(DIALOG.danger)
                      .attrs({
                        type: 'button',
                        'aria-label': t('Delete the chat with {title}', {
                          title,
                        }),
                      })
                      .on(
                        'click',
                        Message.ClickedDeleteListed({ chatId: face.id }),
                      )
                      .children(t('Delete')),
              ),
            )
        }),
      ),
      faces.length === 0
        ? emptyState({ icon: chatIcon(h), title: t('Nobody waits here') }, h)
        : null,
    )
}

/** Settings → Chats. */
export const shownChatSettings = (model: Model, h: H) => {
  const rules = rulesOf(model)
  const networks = networksOf(model.accounts).filter(network =>
    can(network, 'talk', model.reportedFeatures),
  )
  return [
    settingsGroup(
      {
        key: 'service-chats',
        hint: t(
          '“You are now friends”, “joined Telegram” and other lines a network writes by itself. The chat comes back with the first message; until then the search and Contacts find it.',
        ),
      },
      switchRow(
        null,
        t('Hide chats nobody wrote in'),
        '',
        rules.hideService,
        shownMessage(ShownMessage.ToggledHideService()),
        h,
      ),
      h,
    ),
    networks.length === 0
      ? null
      : settingsGroup(
          {
            title: t('Put people I never answered aside'),
            hint: t(
              'They wait under “Not answered yet” over the chats of their network, without a number or a notification. People in your contacts stay in the list. Other networks do not say whether you ever answered.',
            ),
          },
          networks.map(network =>
            switchRow(
              null,
              networkName[network],
              '',
              setsAside(rules, network),
              shownMessage(ShownMessage.ToggledStrangersApart({ network })),
              h,
            ),
          ),
          h,
        ),
    settingsGroup(
      {
        key: 'quiet-shares',
        hint: t(
          'In private chats: a post, a story, a link or a forwarded message without a word of their own. The chat stays in the list, without a number.',
        ),
      },
      switchRow(
        null,
        t('Shared posts and stories don’t notify'),
        '',
        rules.quietShares,
        shownMessage(ShownMessage.ToggledQuietShares()),
        h,
      ),
      h,
    ),
  ]
}
