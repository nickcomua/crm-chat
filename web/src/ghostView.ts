/**
 * A chat's ghost mode (ghost.ts): one choice, in the menu of the chat and in
 * the profile of a person, which also says what it does.
 */
import type { Html } from 'effect/ui/html'

import { personOfChat } from './addressBookState'
import type { Chat } from './generated/core'
import { type GhostMode, chatsWith, ghostMode, ghostWhy } from './ghost'
import { ghostIcon } from './icons'
import type { Model } from './main'
import { MENU, MENU_ITEM, SUBMENU, menuLabel, menuValue } from './menuParts'
import { Message } from './message'
import { networkName, networkOfChat } from './networks'
import { profileGroup } from './profileParts'
import { pickRow } from './settingsParts'
import { locale, t } from './words'

/** Whether a chat is with one person, who can have a switch of their own. */
export const hasGhostPerson = (chat: Pick<Chat, 'kind'>): boolean =>
  chat.kind === 'Dialog'

const nameOf = (model: Model, chat: Chat): string => {
  const joined = personOfChat(model.addressBook.book.people, chat.id)?.name
  return joined === undefined || joined === '' ? chat.title : joined
}

/** What a chat can be set to: a group has no person to set it for. */
const choicesFor = (chat: Pick<Chat, 'kind'>): ReadonlyArray<GhostMode> =>
  hasGhostPerson(chat)
    ? ['General', 'Always', 'Never', 'Chat']
    : ['General', 'Chat']

export const ghostLabel = (
  model: Model,
  chat: Chat,
  mode: GhostMode,
): string => {
  switch (mode) {
    case 'General':
      // A topic of a group it is on in, or a post's comments.
      return ghostWhy(model, chat.id) === 'thread'
        ? t('As in the whole chat')
        : t('As in Settings')
    case 'Always':
      return t('On with {name}', { name: nameOf(model, chat) })
    case 'Never':
      return t('Off with {name}', { name: nameOf(model, chat) })
    case 'Chat':
      return t('Only in this chat')
  }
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
  switch (ghostMode(model, chat.id)) {
    case 'Chat':
      return t(
        '{name} does not see what you read or play here, or that you type.',
        { name },
      )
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

/** The choice in a person's profile. */
export const ghostSection = (model: Model, chat: Chat, h: Html.H<Message>) => {
  if (!hasGhostPerson(chat)) {
    return null
  }
  return profileGroup(
    {
      key: 'ghost',
      class: 'tg-profile-ghost',
      hint: [
        h.span.key('now').children(`${ghostExplained(model, chat)} `),
        h.span
          .key('order')
          .children(t('What is chosen here goes before Settings.')),
      ],
    },
    [
      pickRow(
        {
          icon: ghostIcon(h),
          label: t('Ghost mode'),
          value: ghostMode(model, chat.id),
          options: choicesFor(chat).map(
            mode => [mode, ghostLabel(model, chat, mode)] as const,
          ),
        },
        value =>
          Message.ChoseGhost({
            chatId: chat.id,
            choice: choicesFor(chat).find(mode => mode === value) ?? 'General',
          }),
        h,
      ),
    ],
    h,
  )
}

/** "Ghost mode" in the chat's menu: what it is set to, and the choices. */
export const ghostItem = (model: Model, chat: Chat, h: Html.H<Message>) => {
  const chosen = ghostMode(model, chat.id)
  const now = ghostLabel(model, chat, chosen)
  const open = model.ghostMenuOpen
  return h.div
    .key('ghost')
    .class('relative')
    .children(
      h.button
        .class(MENU_ITEM)
        .attrs({
          type: 'button',
          role: 'menuitem',
          'aria-label': t('Ghost mode'),
          'aria-description': now,
          'aria-haspopup': 'menu',
          'aria-expanded': open ? 'true' : 'false',
        })
        .on('click', Message.ClickedGhostMenu())
        .children(
          ...menuLabel(ghostIcon(h), t('Ghost mode'), h),
          menuValue(now, h),
        ),
      open
        ? h.div
            .class(`${MENU} ${SUBMENU}`)
            .attrs({ role: 'menu', 'aria-label': t('Ghost mode') })
            .children(
              ...choicesFor(chat).map(mode =>
                h.button
                  .key(mode)
                  .class(MENU_ITEM)
                  .attrs({
                    type: 'button',
                    role: 'menuitemradio',
                    'aria-checked': chosen === mode ? 'true' : 'false',
                  })
                  .on(
                    'click',
                    Message.ChoseGhost({ chatId: chat.id, choice: mode }),
                  )
                  .children(ghostLabel(model, chat, mode)),
              ),
            )
        : null,
    )
}
