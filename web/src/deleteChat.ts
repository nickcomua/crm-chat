/** Whether a chat can be deleted or left here, and what that is called. */
import type { Chat } from './generated/core'
import type { Model } from './main'
import { canInChat } from './networks'
import { t } from './words'

/**
 * Whether the open chat's menu has Delete chat (Leave group, Leave
 * channel): where the network deletes chats, or makes and leaves groups.
 */
export const canDeleteChat = (model: Model, chat: Chat): boolean =>
  canInChat(model, chat.id, 'deleteChat') ||
  (chat.kind === 'Group' && canInChat(model, chat.id, 'groupAdmin'))

/** What the open chat's menu calls Delete chat for each kind, as Telegram. */
export const deleteChatLabel = (kind: Chat['kind']): string =>
  kind === 'Group'
    ? t('Leave group')
    : kind === 'Channel'
      ? t('Leave channel')
      : t('Delete chat')
