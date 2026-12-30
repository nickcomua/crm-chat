/**
 * Whom a chat of several own accounts is written as
 * (docs/plans/own-accounts.md): a small photo at the message field, and a
 * menu with the accounts that are in the chat. Another one shows the same
 * chat as that account has it: its rights, drafts and scheduled messages are
 * its own by themselves. The choice is kept for each chat.
 */
import * as Option from 'effect/Option'
import type { Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { ownLabel, ownLabelSaid } from './accountLabels'
import { accountAvatar } from './accountManager'
import { connectionEnded, faceFor } from './chatFace'
import type { Chat } from './generated/core'
import { checkIcon } from './icons'
import type { Model, Settings } from './main'
import { MENU, MENU_ITEM } from './menuParts'
import { Message } from './message'
import { accountIdOf, accountOfChat } from './networks'
import { chatsOfOne } from './oneIndex'
import { chosenChat, nameOfOne } from './ones'
import { baseChatId } from './topics'
import { t } from './words'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>
type StoreSettings = ($: Step, settings: Settings) => Step

/** The chat is written as its account from now on. */
export const wroteAs = (
  $: Step,
  chatId: string,
  storeSettings: StoreSettings,
): Step => {
  const id = baseChatId(chatId)
  const { model } = $
  const name = nameOfOne(model, id)
  const accountId = accountIdOf(model, id)
  return name === undefined ||
    chatsOfOne(model, id).length < 2 ||
    model.settings.writeAs?.[name] === accountId
    ? $
    : storeSettings($, {
        ...model.settings,
        writeAs: { ...model.settings.writeAs, [name]: accountId },
      })
}

/**
 * The open chat takes nothing from its account: as long as nobody chose that
 * one, the chat goes on as another that may write, if there is one.
 */
export const passOn = (
  $: Step,
  showWriter: ($: Step, chatId: string) => Step,
): Step => {
  const { model } = $
  const open = Option.getOrUndefined(model.maybeOpenChatId)
  if (open === undefined || model.writing.shut?.includes(open) !== true) {
    return $
  }
  const other = chosenChat(model, open)
  return other === open || model.writing.shut.includes(other)
    ? $
    : showWriter($, other)
}

export const writerUpdates = (steps: {
  readonly storeSettings: StoreSettings
  readonly showWriter: ($: Step, chatId: string) => Step
}) => ({
  ClickedWriter: ($: Step): Step =>
    $.evolve({ writerOpen: open => !open, headerMenuOpen: false }),
  ChoseWriter: ($: Step, { chatId }: Of<'ChoseWriter'>): Step => {
    const closed = $.evolve({ writerOpen: false })
    const open = Option.getOrUndefined($.model.maybeOpenChatId)
    return open === undefined ||
      open === chatId ||
      !chatsOfOne($.model, baseChatId(open)).includes(chatId)
      ? closed
      : steps.showWriter(wroteAs(closed, chatId, steps.storeSettings), chatId)
  },
})

/** The photo at the message field; nothing where one account is in the chat. */
export const writerButton = (model: Model, chat: Chat, h: Html.H<Message>) => {
  const id = baseChatId(chat.id)
  const ids = chatsOfOne(model, id)
  const account = accountOfChat(model.accounts, id)
  if (ids.length < 2 || account === undefined) {
    return null
  }
  const open = model.writerOpen
  const said = t('Write as {account}', {
    account: ownLabelSaid(model.accounts, account.id),
  })
  return h.div
    .key('writer')
    .class('relative flex shrink-0')
    .children(
      h.button
        .class(
          'tg-writer flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent p-0 hover:bg-tg-hover pointer-coarse:size-11',
        )
        .attrs({
          type: 'button',
          title: said,
          'aria-label': said,
          'aria-haspopup': 'menu',
          'aria-expanded': open ? 'true' : 'false',
        })
        .on('click', Message.ClickedWriter())
        .children(accountAvatar(model, account, h, 'size-6 text-[11px]')),
      open
        ? h.button
            .key('writer-backdrop')
            .class(
              'fixed inset-0 z-90 cursor-default border-0 bg-transparent p-0',
            )
            .attrs({
              type: 'button',
              'aria-label': t('Close menu'),
              tabindex: '-1',
            })
            .on('click', Message.ClickedWriter())
        : null,
      open
        ? h.div
            .key('writer-menu')
            .class(
              `${MENU} tg-writer-menu animate-menu-in absolute bottom-[calc(100%+0.75rem)] left-0 z-100 w-[15rem]`,
            )
            .attrs({ role: 'menu', 'aria-label': t('Write as') })
            .children(
              ...ids.flatMap(other => {
                const of = accountOfChat(model.accounts, other)
                if (of === undefined) {
                  return []
                }
                const why = connectionEnded(model.connection[of.id])
                  ? t('Logged out')
                  : faceFor(model.faces, other).closed === undefined &&
                      model.writing.shut?.includes(other) !== true
                    ? ''
                    : t('May not write here')
                return [
                  h.button
                    .key(other)
                    .class(MENU_ITEM)
                    .attrs({
                      type: 'button',
                      role: 'menuitemradio',
                      'aria-checked': other === id ? 'true' : 'false',
                    })
                    .on('click', Message.ChoseWriter({ chatId: other }))
                    .children(
                      accountAvatar(model, of, h, 'size-7 text-[12px]'),
                      h.span
                        .class('min-w-0 flex-1')
                        .children(
                          h.span
                            .class('block truncate')
                            .children(ownLabel(model.accounts, of.id)),
                          why === ''
                            ? null
                            : h.span
                                .class(
                                  'block truncate text-[12px] font-normal text-tg-muted',
                                )
                                .children(why),
                        ),
                      other === id
                        ? h.span
                            .class('flex shrink-0 text-tg-primary')
                            .children(checkIcon(h))
                        : null,
                    ),
                ]
              }),
            )
        : null,
    )
}
