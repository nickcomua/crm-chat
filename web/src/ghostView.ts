/**
 * A person's ghost switch (ghost.ts): in their profile, and in the menu of a
 * private chat with them. Both have the same three answers, and the profile
 * says what goes before what.
 */
import type { Html } from 'effect/ui/html'

import { personOfChat } from './addressBookState'
import type { Chat } from './generated/core'
import { type GhostChoice, chatsWith, ghostWith } from './ghost'
import type { Model } from './main'
import { Message } from './message'
import { networkName, networkOfChat } from './networks'
import { locale, t } from './words'

const CHOICES: ReadonlyArray<GhostChoice> = ['General', 'Always', 'Never']

export const ghostChoiceLabel = (choice: GhostChoice): string =>
  choice === 'General'
    ? t('As in Settings')
    : choice === 'Always'
      ? t('Always##ghost mode')
      : t('Never##ghost mode')

/** Whether a chat is with one person, who can have a switch of their own. */
export const hasGhostPerson = (chat: Pick<Chat, 'kind'>): boolean =>
  chat.kind === 'Dialog'

const nameOf = (model: Model, chat: Chat): string => {
  const joined = personOfChat(model.addressBook.book.people, chat.id)?.name
  return joined === undefined || joined === '' ? chat.title : joined
}

/** What someone ghost mode is always on with sees of the online status. */
const onlineExplained = (model: Model, chat: Chat): string => {
  const hidden = model.settings.ghostHidden ?? {}
  const names = (chats: ReadonlyArray<string>) =>
    new Intl.ListFormat(locale()).format([
      ...new Set(chats.map(id => networkName[networkOfChat(model, id)])),
    ])
  const theirs = chatsWith(model, chat.id)
  const kept = theirs.filter(id => hidden[id] !== undefined)
  const shown = theirs.filter(id => hidden[id] === undefined)
  const on = kept.length === 0 ? t('this app') : names(shown)
  return [
    kept.length === 0
      ? ''
      : t('On {names} you two no longer see when the other is online.', {
          names: names(kept),
        }),
    shown.length === 0
      ? ''
      : t(
          'Where {on} shows you online, everybody sees it: only ghost mode in Settings hides that.',
          { on },
        ),
  ]
    .filter(part => part !== '')
    .join(' ')
}

/** What a choice does, for the profile. */
export const ghostExplained = (model: Model, chat: Chat): string => {
  const name = nameOf(model, chat)
  const networks = [
    ...new Set(
      chatsWith(model, chat.id).map(
        id => networkName[networkOfChat(model, id)],
      ),
    ),
  ]
  const where =
    networks.length < 2
      ? ''
      : t(' on {networks}', {
          networks: new Intl.ListFormat(locale()).format(networks),
        })
  switch (ghostWith(model, chat.id)) {
    case 'Always':
      return t(
        '{name} does not see what you read or play, or that you type{where}. {online}',
        { name, where, online: onlineExplained(model, chat) },
      )
    case 'Never':
      return t(
        '{name} sees what you read and play, and that you type{where}, also with ghost mode on in Settings. Your online status still follows Settings.',
        { name, where },
      )
    case 'General':
      return model.settings.ghost
        ? t('Ghost mode is on in Settings.')
        : t('Ghost mode is off in Settings.')
  }
}

/** The person's switch in their profile. */
export const ghostSection = (model: Model, chat: Chat, h: Html.H<Message>) => {
  if (!hasGhostPerson(chat)) {
    return null
  }
  const chosen = ghostWith(model, chat.id)
  return h.div
    .key('ghost')
    .class('tg-profile-ghost border-t border-tg-border px-4 py-3')
    .children(
      h.div
        .class('pb-2 text-[13px] text-tg-muted')
        .children(t('Ghost mode with {name}', { name: nameOf(model, chat) })),
      h.div
        .class('flex gap-1 rounded-tg-well bg-tg-hover p-1')
        .attrs({ role: 'radiogroup', 'aria-label': t('Ghost mode with them') })
        .children(
          ...CHOICES.map(choice =>
            h.button
              .key(choice)
              .class(
                `flex-1 cursor-pointer rounded-tg-button border-0 px-2 py-1.5 text-[14px] font-medium ${chosen === choice ? 'bg-tg-panel text-tg-primary' : 'bg-transparent text-tg-muted'}`,
              )
              .attrs({
                type: 'button',
                role: 'radio',
                'aria-checked': chosen === choice ? 'true' : 'false',
              })
              .on('click', Message.ChoseGhostWith({ chatId: chat.id, choice }))
              .children(ghostChoiceLabel(choice)),
          ),
        ),
      h.p
        .class('m-0 pt-2 text-[13px] text-tg-muted')
        .children(ghostExplained(model, chat)),
      h.p
        .class('m-0 pt-1 text-[13px] text-tg-muted')
        .children(
          t(
            '“Ghost mode here” in a chat goes before this, and this before Settings.',
          ),
        ),
    )
}

/** The three answers as a menu's entries. */
export const ghostMenuEntries = (
  model: Model,
  chat: Chat,
  entryClass: string,
  h: Html.H<Message>,
) => {
  const chosen = ghostWith(model, chat.id)
  return CHOICES.map(choice =>
    h.button
      .key(choice)
      .class(entryClass)
      .attrs({
        role: 'menuitemradio',
        'aria-checked': chosen === choice ? 'true' : 'false',
      })
      .on('click', Message.ChoseGhostWith({ chatId: chat.id, choice }))
      .children(ghostChoiceLabel(choice)),
  )
}
