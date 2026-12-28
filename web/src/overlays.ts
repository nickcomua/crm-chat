/**
 * What opens over the chat shell: a message's context menu (with its
 * reactions), the delete dialog, the forward picker, a chat row's menu, the
 * composer's emoji and sticker panel, a sticker pack, settings and notices.
 * Also the bars the open chat adds: replying or editing above the composer,
 * the search bar under the header, and the header in selection mode.
 */
import * as Option from 'effect/Option'
import type { View } from 'effect/ui'
import { Html } from 'effect/ui/html'

import { accountName, accountsPage } from './accountManager'
import { SettingsTab } from './accountManagerSchema'
import { connectionLine } from './accountTrouble'
import { contactsSettings } from './addressBookView'
import { appLockSettings } from './appLock'
import { autoLoadSettings } from './autoLoad'
import {
  type BackfillStatus,
  type ChatLine,
  type Sender,
  type StoredFace,
  faceFor,
  facesById,
  fileKey,
  shownText,
} from './chatFace'
import { cloneHint } from './cloneLogin'
import { canDeleteChat, deleteChatLabel } from './deleteChat'
import { isExtra } from './duplicates'
import { emojiSections } from './emoji'
import { packTab } from './emojiPacksSchema'
import type { Chat } from './generated/core'
import { gifPanel } from './gifs'
import {
  archiveIcon,
  bellIcon,
  bellOffIcon,
  bookmarkIcon,
  checkIcon,
  closeIcon,
  copyIcon,
  dayIcon,
  downIcon,
  downloadIcon,
  editIcon,
  filterIcon,
  forwardIcon,
  ghostIcon,
  heartIcon,
  infoIcon,
  moonIcon,
  musicIcon,
  personIcon,
  pinIcon,
  quoteIcon,
  readIcon,
  replyIcon,
  searchIcon,
  selectIcon,
  starIcon,
  stickerIcon,
  streamIcon,
  timerIcon,
  translateIcon,
  trashIcon,
  unpinIcon,
  unreadIcon,
  upIcon,
} from './icons'
import { languageSettings } from './languages'
import { desktopSection, isSnoozed } from './later'
import { musicLinkOf } from './library'
import { isMusic } from './libraryUpdates'
import { lookSettings } from './look'
import { isLottie } from './lottie'
import { type Model, isServerId, lineIn, loadedFile } from './main'
import { animatedSticker } from './mediaView'
import { Message } from './message'
import { chatSearchKey } from './messageInfo'
import {
  accountOfChat,
  canHere,
  canInChat,
  networkName,
  networkOfChat,
  selectedNetwork,
  takesStickers,
} from './networks'
import { canStopPoll, retractIcon, stopPollIcon } from './pollView'
import { QUICK_REACTIONS, quickReactionSetting } from './reactions'
import { isUnread, shownFace } from './readHere'
import { hasReplyDialog } from './replying'
import { customEmojiView, emojiText, veiled } from './richText'
import { canBeChosen, pinnedBeside } from './rooms'
import { rowKeys } from './rowKeys'
import {
  memberPicker,
  pickerMembers,
  senderControl,
  senderOf,
} from './senderSearch'
import { shortcutsSettings } from './shortcutsView'
import { SIDE_SCROLL } from './sideScroll'
import { speechSettings } from './speechView'
import { stickerPanel } from './stickerShelf'
import { storyBarSetting } from './storyPlaces'
import { switchRow } from './switchRow'
import type { StickerItem } from './telegram'
import { baseChatId, isTopic } from './topics'
import { undoable } from './undo'
import { looping, silent } from './webKitGtk'
import type { Who } from './whoSchema'
import { english, t, tCount } from './words'
import { closedChat, closedToReactions } from './writing'

export const menuClass =
  'animate-menu-in rounded-tg-menu bg-tg-menu py-1.5 text-tg-text shadow-tg-menu backdrop-blur-[12px]'

const menuItemClass =
  'mx-[0.3rem] flex w-[calc(100%-0.6rem)] cursor-pointer items-center gap-[1.1rem] rounded-tg-item border-0 bg-transparent px-3 py-[0.45rem] text-left text-[14px] font-medium hover:bg-tg-hover disabled:opacity-50'

const backdropClass =
  'fixed inset-0 z-90 cursor-default border-0 bg-transparent'

export const dialogBackdrop =
  'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4'

export const dialogClass =
  'animate-menu-in w-full max-w-[24rem] rounded-tg-panel bg-tg-panel p-4 text-tg-text shadow-tg-panel'

const dialogButton =
  'cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-2 text-[14px] font-semibold case-tg-action hover:bg-tg-hover disabled:opacity-50'
export const primaryButton = `${dialogButton} text-tg-primary`
/** What cannot be taken back: red, where `primaryButton`'s colour would win. */
export const dangerButton = `${dialogButton} text-tg-danger`

const item = (
  icon: View.Input<Message>,
  label: string,
  message: Message,
  h: Html.H<Message>,
  danger = false,
) =>
  h.button
    .class(`${menuItemClass}${danger ? ' text-tg-danger' : ''}`)
    .attrs({ type: 'button', role: 'menuitem' })
    .on('click', message)
    .children(
      h.span
        .class(
          `flex w-5 shrink-0 justify-center ${danger ? 'text-tg-danger' : 'text-tg-muted'}`,
        )
        .children(icon),
      h.span.children(label),
    )

/** A menu at a point, kept on screen. */
const placed = (x: number, y: number, width: string, height: string) => ({
  left: `min(${Math.round(x)}px, calc(100vw - ${width} - 0.5rem))`,
  top: `min(${Math.round(y)}px, calc(100dvh - ${height} - 0.5rem))`,
})

// With the arrow after them they fill the menu's width.
const FIRST_REACTIONS = 8

const reactionsShown = (
  reactions: ReadonlyArray<string>,
  every: boolean,
  anyEmoji: boolean,
): ReadonlyArray<string> =>
  !every
    ? reactions.slice(0, FIRST_REACTIONS)
    : anyEmoji
      ? [
          ...new Set([
            ...reactions,
            ...emojiSections.flatMap(({ emoji }) => emoji),
          ]),
        ]
      : reactions

/**
 * A message's menu, as Telegram's: reactions on top, then Reply, Edit,
 * Copy, Translate, Save, Forward, Select and Delete, as Telegram allows
 * them for the message.
 */
/**
 * Who a message is about besides what a tap on it does: its author, whose
 * message it answers (a tap on the quote goes there) and whose it was before
 * it was forwarded (a tap goes to the original).
 */
const profilesOf = (
  chatId: string,
  line: ChatLine,
  sender: Sender | undefined,
): ReadonlyArray<Who> => {
  const seen = new Set<string>(['', 'me'])
  return [
    line.mine ? undefined : sender,
    { id: line.reply?.senderId ?? '', name: line.reply?.sender ?? '' },
    { id: line.forward?.source ?? '', name: line.forward?.from ?? '' },
  ].flatMap(who => {
    if (who === undefined || seen.has(who.id) || who.name === 'You') {
      return []
    }
    seen.add(who.id)
    return who.name === ''
      ? []
      : [{ id: who.id, name: who.name, accountId: chatId.split(':')[0] ?? '' }]
  })
}

export const messageMenu = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.messageMenu)) {
    return null
  }
  const { chatId, messageId, x, y, actions, everyReaction } =
    model.messageMenu.value
  const line = lineIn(model, chatId, messageId)
  if (line === undefined) {
    return null
  }
  const loaded = Option.getOrUndefined(actions)
  // Nothing can be written there, and a reaction may go as a text of its own.
  const closed = closedChat(model, chatId)
  const reactions = closedToReactions(closed)
    ? []
    : (loaded?.reactions ?? QUICK_REACTIONS)
  // Behind the arrow: the rest of the list, or every emoji there is.
  const anyEmoji =
    loaded?.onlyListedReactions !== true &&
    canInChat(model, chatId, 'anyReaction')
  const every = everyReaction === true
  const width = every ? '19rem' : '14.5rem'
  const canReply = closed === undefined && (loaded?.canReply ?? true)
  const canEdit =
    loaded?.canEdit ??
    (line.mine && (line.media === undefined || line.media.kind !== 'sticker'))
  const canDelete =
    loaded === undefined || loaded.canDeleteForAll || loaded.canDeleteForSelf
  // What was sent to the person is theirs: anything can be saved and
  // forwarded, also what its network protects or shows once.
  const canSave = line.media !== undefined
  const canTranslate =
    line.text !== '' && !line.mine && (loaded?.canTranslate ?? true)
  const sender = senderOf(model, chatId, line)
  const musicLink = musicLinkOf(line)
  return h.div.children(
    h.button
      .class(backdropClass)
      .attrs({ type: 'button', 'aria-label': t('Close menu'), tabindex: '-1' })
      .on('click', Message.ClosedMessageMenu())
      .on('contextmenu', Message.ClosedMessageMenu(), { preventDefault: true }),
    h.div
      .class(`${menuClass} fixed z-100 ${every ? 'w-[19rem]' : 'w-[14.5rem]'}`)
      .style(placed(x, y, width, '30rem'))
      .attrs({
        role: 'menu',
        'aria-label': t('Message menu'),
        // Busy until Telegram says what the message allows.
        'aria-busy':
          Option.isNone(actions) &&
          isServerId(messageId, networkOfChat(model, chatId))
            ? 'true'
            : 'false',
      })
      .children(
        reactions.length === 0 || line.deleted === true
          ? null
          : h.div
              .class(
                every
                  ? 'flex max-h-[13rem] flex-wrap gap-0.5 overflow-y-auto px-2 pt-0.5 pb-1.5'
                  : `flex gap-0.5 overflow-x-auto px-2 pt-0.5 pb-1.5 ${SIDE_SCROLL}`,
              )
              .attrs({ role: 'group', 'aria-label': t('React') })
              .children(
                anyEmoji || reactions.length > FIRST_REACTIONS
                  ? h.button
                      .key('every')
                      .class(
                        'order-last flex size-[2.1rem] shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
                      )
                      .attrs({
                        type: 'button',
                        'aria-label': every
                          ? t('Fewer reactions')
                          : t('More reactions'),
                        'aria-expanded': every ? 'true' : 'false',
                      })
                      .on('click', Message.ToggledEveryReaction())
                      .children(every ? upIcon(h) : downIcon(h))
                  : null,
                ...reactionsShown(reactions, every, anyEmoji).map(emoji =>
                  h.button
                    .key(emoji)
                    .class(
                      `flex size-[2.1rem] shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 text-[1.3rem] hover:bg-tg-hover ${
                        (line.reactions ?? []).some(
                          r => r.emoji === emoji && r.chosen,
                        )
                          ? 'bg-tg-hover'
                          : 'bg-transparent'
                      }`,
                    )
                    .attrs({
                      type: 'button',
                      'aria-label': t('React {emoji}', { emoji }),
                    })
                    .on(
                      'click',
                      Message.ClickedReaction({ chatId, messageId, emoji }),
                    )
                    .children(
                      ...emojiText(emoji, h, 'size-[1.5rem] object-contain'),
                    ),
                ),
              ),
        (line.reactions ?? []).length > 0 &&
          line.deleted !== true &&
          canInChat(model, chatId, 'whoReacted')
          ? item(
              heartIcon(h),
              t('Reactions'),
              Message.OpenedReactors({ chatId, messageId, emoji: '' }),
              h,
            )
          : null,
        canReply && line.deleted !== true
          ? item(
              replyIcon(h),
              t('Reply'),
              Message.ClickedReply({ chatId, messageId }),
              h,
            )
          : null,
        canReply &&
          line.deleted !== true &&
          line.text !== '' &&
          canInChat(model, chatId, 'quoteReplies')
          ? item(
              quoteIcon(h),
              t('Quote and reply'),
              Message.ClickedReplyPart({ chatId, messageId }),
              h,
            )
          : null,
        canEdit &&
          line.deleted !== true &&
          line.poll === undefined &&
          line.location === undefined &&
          line.contacts === undefined
          ? item(
              editIcon(h),
              t('Edit'),
              Message.ClickedEdit({ chatId, messageId }),
              h,
            )
          : null,
        // A poll: take the vote back; its author closes it (pollView.ts).
        line.poll?.revocable === true && line.deleted !== true
          ? item(
              retractIcon(h),
              t('Retract vote'),
              Message.ClickedRetractVote({ chatId, messageId }),
              h,
            )
          : null,
        line.poll !== undefined &&
          !line.poll.closed &&
          line.mine &&
          canStopPoll(model) &&
          canEdit &&
          line.deleted !== true
          ? item(
              stopPollIcon(h),
              t('Stop poll'),
              Message.ClickedStopPoll({ chatId, messageId }),
              h,
            )
          : null,
        line.text === ''
          ? null
          : item(
              copyIcon(h),
              t('Copy text'),
              Message.ClickedCopyText({ chatId, messageId }),
              h,
            ),
        ...profilesOf(chatId, line, sender).map(who =>
          item(
            personIcon(h),
            t('Profile of {name}', { name: who.name }),
            Message.OpenedWho({ who }),
            h,
          ),
        ),
        canTranslate
          ? item(
              translateIcon(h),
              Object.hasOwn(model.translations, `${chatId}/${messageId}`)
                ? t('Hide translation')
                : t('Translate'),
              Message.ClickedTranslate({ chatId, messageId }),
              h,
            )
          : null,
        canSave
          ? item(
              downloadIcon(h),
              t('Save to device'),
              Message.ClickedSaveMedia({ chatId, messageId }),
              h,
            )
          : null,
        // The music library (library.ts): a message's song, or its link.
        canSave && isMusic(line.media)
          ? item(
              musicIcon(h),
              t('Add to library'),
              Message.ClickedKeepSong({ chatId, messageId }),
              h,
            )
          : null,
        musicLink === undefined
          ? null
          : item(
              musicIcon(h),
              t('Add link to library'),
              Message.ClickedKeepLink({ chatId, messageId, url: musicLink }),
              h,
            ),
        line.media?.kind === 'videoNote'
          ? item(
              searchIcon(h),
              t('Open full screen'),
              Message.ClickedRoundFullscreen({ chatId, messageId }),
              h,
            )
          : null,
        line.media?.kind === 'sticker' && line.media.setId !== undefined
          ? item(
              stickerIcon(h),
              t('View sticker pack'),
              Message.ClickedOpenPack({ setId: line.media.setId }),
              h,
            )
          : null,
        line.media?.kind === 'animation' &&
          line.deleted !== true &&
          line.sending !== true &&
          canInChat(model, chatId, 'saveGifs')
          ? item(
              bookmarkIcon(h),
              t('Save GIF'),
              Message.ClickedSaveGif({ chatId, messageId }),
              h,
            )
          : null,
        line.media?.kind === 'sticker'
          ? item(
              bookmarkIcon(h),
              t('Save sticker'),
              Message.ClickedSaveSticker({ chatId, messageId }),
              h,
            )
          : null,
        loaded?.canReplace === true && line.deleted !== true
          ? // A label around a hidden file input opens the shell's picker.
            h.label
              .key('replace')
              .class(menuItemClass)
              .children(
                h.span
                  .class('flex shrink-0 text-tg-muted')
                  .children(editIcon(h)),
                h.span.children(
                  line.media?.kind === 'document'
                    ? t('Replace the file')
                    : t('Replace the photo or video'),
                ),
                h.input
                  .class('sr-only')
                  .attrs({
                    type: 'file',
                    'aria-label': t('Replace the file'),
                    ...(line.media?.kind === 'document'
                      ? {}
                      : { accept: 'image/*,video/*' }),
                  })
                  .on('change', ({ files }) =>
                    Message.ChoseReplacement({ chatId, messageId, files }),
                  ),
              )
          : null,
        loaded?.canSeeReaders === true && line.deleted !== true
          ? item(
              readIcon(h),
              t('Who read it'),
              Message.ClickedRoster({
                of: { chatId, messageId, title: t('Read by') },
              }),
              h,
            )
          : null,
        loaded?.canPin === true && line.deleted !== true
          ? item(
              line.pinned === true ? unpinIcon(h) : pinIcon(h),
              line.pinned === true ? t('Unpin') : t('Pin'),
              // Whether members are told is asked first (pins.ts).
              line.pinned !== true && canInChat(model, chatId, 'pinNotice')
                ? Message.AskedPin({ chatId, messageId })
                : Message.ClickedPinMessage({
                    chatId,
                    messageId,
                    pinned: line.pinned !== true,
                  }),
              h,
            )
          : null,
        canInChat(model, chatId, 'starMessages') &&
          isServerId(messageId, networkOfChat(model, chatId)) &&
          line.deleted !== true
          ? item(
              starIcon(h),
              line.extras?.starred === true ? t('Remove star') : t('Star'),
              Message.ClickedStar({
                chatId,
                messageId,
                starred: line.extras?.starred !== true,
              }),
              h,
            )
          : null,
        isServerId(messageId, networkOfChat(model, chatId))
          ? item(
              forwardIcon(h),
              t('Forward'),
              Message.ClickedForward({ chatId, messageIds: [messageId] }),
              h,
            )
          : null,
        isServerId(messageId, networkOfChat(model, chatId)) &&
          line.deleted !== true
          ? item(
              timerIcon(h),
              t('Remind me'),
              Message.ClickedRemind({ chatId, messageId }),
              h,
            )
          : null,
        canInChat(model, chatId, 'keepMessages') &&
          isServerId(messageId, networkOfChat(model, chatId)) &&
          line.deleted !== true
          ? item(
              bookmarkIcon(h),
              t('Keep'),
              Message.ClickedKeepMessage({ chatId, messageId }),
              h,
            )
          : null,
        canInChat(model, chatId, 'startThreads') &&
          isTopic(chatId) &&
          isServerId(messageId, networkOfChat(model, chatId)) &&
          line.deleted !== true
          ? item(
              replyIcon(h),
              t('Start a thread'),
              Message.OpenedNewThread({ chatId, messageId, post: false }),
              h,
            )
          : null,
        item(
          selectIcon(h),
          t('Select'),
          Message.ClickedSelect({ chatId, messageId }),
          h,
        ),
        // A group member's messages, in the in-chat search (senderSearch.ts).
        sender === undefined || !canInChat(model, chatId, 'search')
          ? null
          : item(
              searchIcon(h),
              t('Messages from {sender}', { sender: sender.name }),
              Message.ClickedMessagesFrom({ chatId, sender }),
              h,
            ),
        item(
          infoIcon(h),
          t('Details'),
          Message.ClickedDetails({ chatId, messageId }),
          h,
        ),
        canDelete &&
          (line.deleted !== true ||
            // Only here now; the network's client says when it can.
            (line.expired === true && loaded?.canDeleteForSelf === true))
          ? item(
              trashIcon(h),
              t('Delete'),
              Message.ClickedDelete({ chatId, messageIds: [messageId] }),
              h,
              true,
            )
          : null,
      ),
  )
}

/** Asks before deleting, as Telegram does, with "for everyone" when it can. */
export const deleteDialog = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.deleting)) {
    return null
  }
  const {
    chatId,
    messageIds,
    forAll,
    canForAll,
    canForSelf,
    goesWith,
    asking,
  } = model.deleting.value
  const chat = model.accounts
    .find(account => account.id === model.selectedAccountId)
    ?.chats.find(known => known.id === chatId)
  const many = messageIds.length > 1
  const network = networkName[networkOfChat(model, chatId)]
  // Not every network deletes for oneself alone, nor what others wrote.
  const refused = !canForAll && !canForSelf
  return h.div.class(dialogBackdrop).children(
    h.div
      .class(dialogClass)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': many ? t('Delete messages') : t('Delete message'),
      })
      .children(
        h.h2
          .class('m-0 mb-2 text-[18px] font-semibold')
          .children(
            many
              ? tCount(
                  messageIds.length,
                  'Delete {count} message',
                  'Delete {count} messages',
                )
              : t('Delete message'),
          ),
        h.p
          .class('m-0 mb-3 text-[15px]')
          .children(
            refused
              ? t('{network} deletes only your own messages.', { network })
              : many
                ? t('Are you sure you want to delete these messages?')
                : t('Are you sure you want to delete this message?'),
          ),
        !refused && goesWith.length > 0
          ? h.p
              .class('m-0 mb-3 text-[14px] text-tg-muted')
              .children(
                goesWith.length === 1
                  ? t(
                      'It came with another file, and {network} deletes only both together.',
                      { network },
                    )
                  : tCount(
                      goesWith.length,
                      'It came with {count} other file, and {network} deletes only all of them together.',
                      'It came with {count} other files, and {network} deletes only all of them together.',
                      { network },
                    ),
              )
          : null,
        canForAll && !canForSelf
          ? h.p
              .class('m-0 mb-3 text-[14px] text-tg-muted')
              .children(t('On {network} it goes for everyone.', { network }))
          : null,
        // Else the person would think the others lose it too.
        !canForAll && canForSelf && chat?.kind !== 'Saved'
          ? h.p
              .class('m-0 mb-3 text-[14px] text-tg-muted')
              .children(
                many
                  ? t('They are deleted for you only.')
                  : t('It is deleted for you only.'),
              )
          : null,
        canForAll && canForSelf
          ? h.label
              .class('mb-2 flex cursor-pointer items-center gap-3 text-[15px]')
              .children(
                h.input
                  .class('size-[1.1rem] accent-[var(--tg-primary)]')
                  .attrs({ type: 'checkbox' })
                  .prop('checked', forAll)
                  .on('change', Message.ToggledDeleteForAll()),
                chat?.kind === 'Dialog'
                  ? t('Also delete for {chat}', { chat: chat.title })
                  : t('Delete for everyone'),
              )
          : null,
        h.div.class('flex justify-end gap-1').children(
          h.button
            .class(primaryButton)
            .attrs({ type: 'button' })
            .on('click', Message.ClosedDeleteDialog())
            .children(refused ? t('Close') : t('Cancel')),
          refused
            ? null
            : h.button
                .class(dangerButton)
                .attrs({ type: 'button' })
                .disabled(asking)
                .on('click', Message.ConfirmedDelete())
                .children(t('Delete')),
        ),
      ),
  )
}

/**
 * Asks before the open chat's Delete chat, as Telegram does: a private
 * chat may go for the other side too, where Telegram allows it; a group or
 * channel is left.
 */
export const deleteChatDialog = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.deletingChat)) {
    return null
  }
  const { chatId, revoke } = model.deletingChat.value
  const chat = model.accounts
    .flatMap(account => account.chats)
    .find(known => known.id === chatId)
  const kind = chat?.kind ?? 'Dialog'
  const title = chat?.title ?? ''
  const heading =
    kind === 'Group'
      ? t('Leave group')
      : kind === 'Channel'
        ? t('Leave channel')
        : t('Delete chat')
  const question =
    kind === 'Group' || kind === 'Channel'
      ? t('Are you sure you want to leave {title}?', { title })
      : kind === 'Saved'
        ? t('Are you sure you want to delete all messages in Saved Messages?')
        : t('Are you sure you want to delete the chat with {title}?', { title })
  const canForAll =
    kind === 'Dialog' && faceFor(model.faces, chatId).canDeleteForAll === true
  return h.div.class(dialogBackdrop).children(
    h.div
      .class(dialogClass)
      .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': heading })
      .children(
        h.h2.class('m-0 mb-2 text-[18px] font-semibold').children(heading),
        h.p.class('m-0 mb-3 text-[15px]').children(question),
        canForAll
          ? h.label
              .class('mb-2 flex cursor-pointer items-center gap-3 text-[15px]')
              .children(
                h.input
                  .class('size-[1.1rem] accent-[var(--tg-primary)]')
                  .attrs({ type: 'checkbox' })
                  .prop('checked', revoke)
                  .on('change', Message.ToggledDeleteChatForAll()),
                t('Also delete for {title}', { title }),
              )
          : null,
        h.div
          .class('flex justify-end gap-1')
          .children(
            h.button
              .class(primaryButton)
              .attrs({ type: 'button' })
              .on('click', Message.ClosedDeleteChatDialog())
              .children(t('Cancel')),
            h.button
              .class(dangerButton)
              .attrs({ type: 'button' })
              .on('click', Message.ConfirmedDeleteChat())
              .children(heading),
          ),
      ),
  )
}

/** Asks before logging the account out; stays while Telegram does it. */
export const logOutDialog = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.loggingOut)) {
    return null
  }
  const { accountId, busy } = model.loggingOut.value
  const account = model.accounts.find(known => known.id === accountId)
  const name = account === undefined ? '' : accountName(model, account)
  const twice = isExtra(model, accountId)
  const gone = twice || model.connection[accountId] === 'LoggedOut'
  const action = gone ? t('Remove') : t('Log out')
  return h.div.class(dialogBackdrop).children(
    h.div
      .class(dialogClass)
      .attrs({ role: 'dialog', 'aria-modal': 'true', 'aria-label': action })
      .children(
        h.h2.class('m-0 mb-2 text-[18px] font-semibold').children(action),
        h.p
          .class('m-0 mb-3 text-[15px]')
          .children(
            name === ''
              ? t('Are you sure you want to log out?')
              : twice
                ? t(
                    '{name} was added twice. Remove this login? The other one stays, with its chats.',
                    { name },
                  )
                : gone
                  ? t(
                      'Remove {name} from this app? Its chats here go with it.',
                      { name },
                    )
                  : t('Are you sure you want to log out of {name}?', { name }),
          ),
        h.div.class('flex justify-end gap-1').children(
          h.button
            .class(primaryButton)
            .attrs({ type: 'button' })
            .disabled(busy)
            .on('click', Message.ClosedLogOutDialog())
            .children(t('Cancel')),
          h.button
            .class(dangerButton)
            .attrs({ type: 'button' })
            .disabled(busy)
            .on('click', Message.ConfirmedLogOut())
            .children(
              busy ? (gone ? t('Removing…') : t('Logging out…')) : action,
            ),
        ),
      ),
  )
}

/**
 * Telegram's order: pinned first, then its sort key, else the last date.
 * Telegram's key is the last message's date in its upper 32 bits; the other
 * networks' keys are dates in units of their own (seconds, milliseconds), so
 * their chats take the same key made from their date.
 */
const byOrder = (model: Pick<Model, 'accounts' | 'faces'>) => {
  const faces = facesById(model.faces)
  // Sorting asks for each chat's key some twenty times.
  const keys = new Map<string, ReturnType<typeof keyOf>>()
  const key = (chat: Chat) => {
    const known = keys.get(chat.id) ?? keyOf(chat)
    keys.set(chat.id, known)
    return known
  }
  const keyOf = (chat: Chat) => {
    const face = faces.get(chat.id)
    const date = face?.date ?? 0
    const network =
      accountOfChat(model.accounts, chat.id)?.network ?? 'telegram'
    return {
      pinned: face?.pinned === true,
      order:
        network !== 'telegram' && date > 0
          ? BigInt(Math.trunc(date)) << 32n
          : BigInt(face?.order ?? 0),
      date,
    }
  }
  return (a: Chat, b: Chat): number => {
    const left = key(a)
    const right = key(b)
    if (left.pinned !== right.pinned) {
      return left.pinned ? -1 : 1
    }
    if (left.order !== right.order) {
      return left.order > right.order ? -1 : 1
    }
    return right.date - left.date
  }
}

/** The chat list's row keys (rowKeys.ts), by what `byOrder` sorts by. */
const chatRowKeys = (
  faces: ReadonlyArray<StoredFace>,
  chats: ReadonlyArray<Chat>,
): ReadonlyArray<string> =>
  rowKeys(chats, ({ id }) => {
    const { pinned, order, date } = faceFor(faces, id)
    return [pinned === true, order, date]
  })

export { byOrder, chatRowKeys }

/** The moves a pinned chat has: up, down, or neither. */
const pinnedMoves = (
  model: Model,
  chatId: string,
): ReadonlyArray<readonly [string, number]> => {
  const order = pinnedBeside(model, chatId)
  const at = order.indexOf(chatId)
  return [
    ...(at > 0 ? [[t('Move up'), -1] as const] : []),
    ...(at >= 0 && at < order.length - 1 ? [[t('Move down'), 1] as const] : []),
  ]
}

/**
 * What a chat's menu has: pin, archive, mute, mark read, snooze, remind me.
 * `inList`: also what is about its place there, and what its header does by
 * itself.
 */
export const chatMenuItems = (
  model: Model,
  chatId: string,
  inList: boolean,
  h: Html.H<Message>,
) => {
  const face = shownFace(model, chatId)
  const pinned = face.pinned === true
  const archived = face.archived === true
  const muted = face.muted === true
  const unread = isUnread(face)
  const chat = model.accounts
    .flatMap(account => account.chats)
    .find(known => known.id === chatId)
  // What the chat's network has (networks.ts).
  return [
    canInChat(model, chatId, 'pinChats')
      ? item(
          pinned ? unpinIcon(h) : pinIcon(h),
          pinned ? t('Unpin') : t('Pin'),
          Message.ClickedPinChat({ chatId, pinned: !pinned }),
          h,
        )
      : null,
    // One up or down among the pinned chats; on a screen with a mouse they
    // are dragged too (rooms.ts).
    ...(inList && pinned && canInChat(model, chatId, 'orderPins')
      ? pinnedMoves(model, chatId).map(([label, by]) =>
          item(
            by < 0 ? upIcon(h) : downIcon(h),
            label,
            Message.ClickedMovePinned({ chatId, by }),
            h,
          ),
        )
      : []),
    canInChat(model, chatId, 'archive')
      ? item(
          archiveIcon(h),
          archived ? t('Unarchive') : t('Archive'),
          Message.ClickedArchiveChat({ chatId, archived: !archived }),
          h,
        )
      : null,
    // The row opens the chat; this is what its picture and name lead to.
    inList && baseChatId(chatId) === chatId
      ? item(
          personIcon(h),
          t('View profile'),
          Message.OpenedWho({
            who: { id: '', chatId, name: face.title ?? '' },
          }),
          h,
        )
      : null,
    canInChat(model, chatId, 'mute')
      ? item(
          muted ? bellIcon(h) : bellOffIcon(h),
          muted ? t('Unmute') : t('Mute'),
          Message.ClickedMuteChat({ chatId, muted: !muted }),
          h,
        )
      : null,
    canInChat(model, chatId, 'noticeLevels') ||
    canInChat(model, chatId, 'muteFor')
      ? item(
          bellIcon(h),
          t('Notifications…'),
          Message.OpenedNotices({ chatId }),
          h,
        )
      : null,
    canInChat(model, chatId, 'markUnread')
      ? item(
          unreadIcon(h),
          unread ? t('Mark as read') : t('Mark as unread'),
          Message.ClickedMarkRead({ chatId, read: unread }),
          h,
        )
      : null,
    // On every network: these are kept on this device (later.ts).
    isSnoozed(model, chatId)
      ? item(bellIcon(h), t('Unsnooze'), Message.ClickedUnsnooze({ chatId }), h)
      : item(moonIcon(h), t('Snooze'), Message.ClickedSnooze({ chatId }), h),
    item(timerIcon(h), t('Remind me'), Message.ClickedRemind({ chatId }), h),
    inList && canBeChosen(model, chatId)
      ? item(
          checkIcon(h),
          t('Choose'),
          Message.ClickedChooseChats({ chatId }),
          h,
        )
      : null,
    chat === undefined || !canDeleteChat(model, chat)
      ? null
      : item(
          trashIcon(h),
          deleteChatLabel(chat.kind),
          Message.ClickedDeleteListed({ chatId }),
          h,
          true,
        ),
  ]
}

/** The menu of a chat's row, where it was asked for. */
export const chatMenu = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.chatMenu)) {
    return null
  }
  const { chatId, x, y } = model.chatMenu.value
  return h.div.children(
    h.button
      .class(backdropClass)
      .attrs({ type: 'button', 'aria-label': t('Close menu'), tabindex: '-1' })
      .on('click', Message.ClosedChatMenu())
      .on('contextmenu', Message.ClosedChatMenu(), { preventDefault: true }),
    h.div
      .class(`${menuClass} fixed z-100 w-[13.5rem]`)
      .style(placed(x, y, '13.5rem', '28rem'))
      .attrs({ role: 'menu', 'aria-label': t('Chat actions') })
      .children(...chatMenuItems(model, chatId, true, h)),
  )
}

/** A sticker in an opened pack: its still, and its animation over it. */
const playingSticker = (
  model: Model,
  sticker: StickerItem,
  h: Html.H<Message>,
) =>
  h.span
    .class(
      'relative block size-full [&:has([data-lottie=playing])>img]:invisible',
    )
    .children(
      stickerImage(model, sticker, h),
      animatedSticker(model, sticker, h),
    )

/** A sticker's picture: its loaded file, or a soft placeholder. */
export const stickerImage = (
  model: Model,
  sticker: StickerItem,
  h: Html.H<Message>,
) => {
  const animated = isLottie(sticker.mime)
  const fileId =
    animated && sticker.thumbFileId !== undefined
      ? sticker.thumbFileId
      : sticker.fileId
  const url = model.files[fileKey(model.selectedAccountId, fileId)]
  if (url === undefined || url === '' || url === 'failed') {
    return h.span
      .class(
        'block size-full animate-skeleton-pulse rounded-tg-media bg-tg-hover motion-reduce:animate-none',
      )
      .children(
        animated && sticker.thumbFileId === undefined ? sticker.emoji : null,
      )
  }
  return sticker.mime === 'video/webm'
    ? h.video
        // By its file, never another in the same element (mediaView.ts).
        .key(`video:${url}`)
        .class('block size-full object-contain')
        .attrs({ src: url, autoplay: '', ...looping(), playsinline: '' })
        .prop('muted', silent().muted)
        .prop('volume', silent().volume)
    : h.img
        .class('block size-full object-contain')
        .attrs({ src: url, alt: sticker.emoji, draggable: 'false' })
}

const stickerGrid = (
  model: Model,
  stickers: ReadonlyArray<StickerItem>,
  h: Html.H<Message>,
  playing = false,
) =>
  h.div
    .class('grid grid-cols-[repeat(auto-fill,minmax(4.5rem,1fr))] gap-1 p-2')
    .children(
      ...stickers.map((sticker, index) =>
        h.button
          .key(`${sticker.fileId}:${index}`)
          .class(
            'tg-sticker-choice aspect-square cursor-pointer rounded-tg-media border-0 bg-transparent p-1 hover:bg-tg-hover',
          )
          .attrs({
            type: 'button',
            'aria-label': t('Sticker {emoji}', { emoji: sticker.emoji }),
          })
          .on('click', Message.ClickedSticker({ sticker }))
          .children(
            playing
              ? playingSticker(model, sticker, h)
              : stickerImage(model, sticker, h),
          ),
      ),
    )

export const tabClass = (active: boolean) =>
  `cursor-pointer rounded-tg-pill border-0 px-3 py-1 text-[14px] font-medium ${
    active
      ? 'bg-tg-primary text-tg-primary-text'
      : 'bg-transparent text-tg-muted hover:bg-tg-hover'
  }`

/**
 * The panel's emoji, as Telegram's: the ones used last, then all of
 * Apple's by section, a tab for each section.
 */
const emojiPicker = (model: Model, h: Html.H<Message>) => {
  // The open chat's own, first; each has a tab (emojiPacks.ts).
  const packs = Option.contains(model.maybeOpenChatId, model.emojiPacks.chatId)
    ? model.emojiPacks.packs.filter(pack => pack.emoji.length > 0)
    : []
  const pack = packs.find(one => packTab(one.id) === model.emojiTab)
  const sections = [
    ...(model.recentEmoji.length === 0
      ? []
      : [{ name: t('Recent'), icon: '🕒', emoji: model.recentEmoji }]),
    ...emojiSections,
  ]
  const shown =
    pack === undefined
      ? (sections.find(section => section.name === model.emojiTab) ??
        sections[0])
      : undefined
  return h.div.class('flex min-h-0 flex-1 flex-col').children(
    h.div
      .class(
        'tg-emoji-grid grid min-h-0 flex-1 grid-cols-[repeat(auto-fill,minmax(2.5rem,1fr))] content-start overflow-y-auto p-2',
      )
      .attrs({
        role: 'group',
        'aria-label':
          pack?.title ?? (shown === undefined ? t('Emoji') : t(shown.name)),
      })
      .children(
        ...(pack?.emoji ?? []).map(({ emoji, name, insert }) => {
          const src = loadedFile(model, emoji.fileId)
          return h.button
            .key(`pack:${emoji.id}`)
            .class(
              'flex aspect-square cursor-pointer items-center justify-center rounded-tg-button border-0 bg-transparent p-0 hover:bg-tg-hover',
            )
            .attrs({ type: 'button', 'aria-label': name, title: name })
            .on('click', Message.ClickedPackEmoji({ insert }))
            .children(
              src === undefined
                ? h.span
                    .class('size-[1.75rem] rounded-tg-round bg-tg-hover')
                    .attr('aria-hidden', 'true')
                : customEmojiView(
                    { src, mime: emoji.mime },
                    name,
                    h,
                    'size-[1.75rem] object-contain',
                  ),
            )
        }),
        ...(shown?.emoji ?? []).map(emoji =>
          h.button
            .key(emoji)
            .class(
              'flex aspect-square cursor-pointer items-center justify-center rounded-tg-button border-0 bg-transparent p-0 hover:bg-tg-hover',
            )
            .attrs({ type: 'button', 'aria-label': emoji })
            .on('click', Message.ClickedEmojiChoice({ emoji }))
            .children(...emojiText(emoji, h, 'size-[1.75rem] object-contain')),
        ),
      ),
    h.div
      .class(
        `flex shrink-0 justify-between gap-0.5 overflow-x-auto border-t border-tg-border px-1 py-1 ${SIDE_SCROLL}`,
      )
      .attrs({ role: 'tablist', 'aria-label': t('Emoji sections') })
      .children(
        ...packs.map(one =>
          h.button
            .key(packTab(one.id))
            .class(
              `h-[2.25rem] max-w-[8rem] shrink-0 cursor-pointer truncate rounded-tg-button border-0 px-2 text-[13px] text-tg-text ${
                one === pack ? 'bg-tg-hover' : 'bg-transparent opacity-60'
              }`,
            )
            .attrs({
              type: 'button',
              role: 'tab',
              title: one.title,
              'aria-selected': one === pack ? 'true' : 'false',
            })
            .on('click', Message.ClickedEmojiTab({ tab: packTab(one.id) }))
            .children(one.title),
        ),
        ...sections.map(section =>
          h.button
            .key(section.name)
            .class(
              `flex size-[2.25rem] shrink-0 cursor-pointer items-center justify-center rounded-tg-button border-0 p-0 ${
                section === shown ? 'bg-tg-hover' : 'bg-transparent opacity-60'
              }`,
            )
            .attrs({
              type: 'button',
              role: 'tab',
              'aria-label': t(section.name),
              'aria-selected': section === shown ? 'true' : 'false',
            })
            .on('click', Message.ClickedEmojiTab({ tab: section.name }))
            .children(
              ...emojiText(section.icon, h, 'size-[1.375rem] object-contain'),
            ),
        ),
      ),
  )
}

/**
 * The composer's panel, as Telegram's: emoji to type, and the account's
 * sticker packs (recent ones first) to send.
 */
export const composerPanel = (model: Model, h: Html.H<Message>) => {
  if (model.composerTool === 'Closed') {
    return null
  }
  return h.div
    .class(
      'mx-auto mb-2 flex h-[min(18rem,40dvh)] w-[calc(100%-1.5rem)] max-w-[calc(var(--tg-column)+1rem)] flex-col overflow-hidden rounded-tg-bar bg-tg-panel shadow-tg-edge md:w-[calc(100%-2rem)]',
    )
    .attrs({
      role: 'dialog',
      'aria-label': t('Emoji and stickers'),
      'data-no-swipe': '',
    })
    .children(
      h.div
        .class('flex shrink-0 gap-1 border-b border-tg-border px-2 py-1.5')
        .attrs({ role: 'tablist' })
        .children(
          h.button
            .class(tabClass(model.composerTool === 'Emoji'))
            .attrs({
              type: 'button',
              role: 'tab',
              'aria-selected':
                model.composerTool === 'Emoji' ? 'true' : 'false',
            })
            .on('click', Message.ClickedComposerTab({ tab: 'Emoji' }))
            .children(t('Emoji')),
          // Stickers go anywhere pictures do (stickerShelf.ts).
          takesStickers(selectedNetwork(model))
            ? h.button
                .class(tabClass(model.composerTool === 'Stickers'))
                .attrs({
                  type: 'button',
                  role: 'tab',
                  'aria-selected':
                    model.composerTool === 'Stickers' ? 'true' : 'false',
                })
                .on('click', Message.ClickedComposerTab({ tab: 'Stickers' }))
                .children(t('Stickers'))
            : null,
          canHere(model, 'gifs')
            ? h.button
                .class(tabClass(model.composerTool === 'Gifs'))
                .attrs({
                  type: 'button',
                  role: 'tab',
                  'aria-selected':
                    model.composerTool === 'Gifs' ? 'true' : 'false',
                })
                .on('click', Message.ClickedComposerTab({ tab: 'Gifs' }))
                .children(t('GIFs'))
            : null,
        ),
      model.composerTool === 'Emoji'
        ? emojiPicker(model, h)
        : model.composerTool === 'Gifs'
          ? gifPanel(model, h)
          : stickerPanel(model, h),
    )
}

/** A sticker pack opened from a sticker: its stickers, and Add or Remove. */
export const packDialog = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.pack)) {
    return null
  }
  const { setId, pack, busy } = model.pack.value
  const loaded = Option.getOrUndefined(pack)
  const chatOpen = Option.isSome(model.maybeOpenChatId)
  return h.div.class(dialogBackdrop).children(
    h.div
      .class(`${dialogClass} flex max-h-[min(36rem,85dvh)] flex-col p-0`)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': loaded === undefined ? t('Sticker pack') : loaded.title,
      })
      .children(
        h.div
          .class('flex items-center gap-2 border-b border-tg-border px-3 py-2')
          .children(
            h.button
              .class(
                'flex size-9 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
              )
              .attrs({ type: 'button', 'aria-label': t('Close') })
              .on('click', Message.ClosedPack())
              .children(closeIcon(h)),
            h.div
              .class('min-w-0 flex-1 truncate text-[16px] font-semibold')
              .children(loaded?.title ?? t('Sticker pack')),
          ),
        h.div.class('min-h-0 flex-1 overflow-y-auto').children(
          loaded === undefined
            ? h.p
                .class('m-0 p-6 text-center text-[14px] text-tg-muted')
                .attr('role', 'status')
                .children(t('Loading stickers…'))
            : chatOpen
              ? stickerGrid(model, loaded.stickers, h, true)
              : h.div
                  .class(
                    'grid grid-cols-[repeat(auto-fill,minmax(4.5rem,1fr))] gap-1 p-2',
                  )
                  .children(
                    ...loaded.stickers.map((sticker, index) =>
                      h.div
                        .key(`${sticker.fileId}:${index}`)
                        .class('aspect-square p-1')
                        .children(playingSticker(model, sticker, h)),
                    ),
                  ),
        ),
        loaded === undefined
          ? null
          : h.div.class('border-t border-tg-border p-2').children(
              h.button
                .class(
                  `w-full cursor-pointer rounded-tg-button-lg border-0 px-4 py-2.5 text-[15px] font-semibold case-tg-action disabled:opacity-60 ${
                    loaded.installed
                      ? 'bg-transparent text-tg-danger hover:bg-tg-hover'
                      : 'bg-tg-primary text-tg-primary-text'
                  }`,
                )
                .attrs({ type: 'button' })
                .disabled(busy)
                .on(
                  'click',
                  Message.ClickedInstallPack({
                    setId,
                    installed: !loaded.installed,
                  }),
                )
                .children(
                  loaded.installed
                    ? tCount(
                        loaded.stickers.length,
                        'Remove {count} sticker',
                        'Remove {count} stickers',
                      )
                    : tCount(
                        loaded.stickers.length,
                        'Add {count} sticker',
                        'Add {count} stickers',
                      ),
                ),
            ),
      ),
  )
}

const TAB_NAMES: Readonly<Record<SettingsTab, string>> = {
  General: english('General'),
  Accounts: english('Accounts'),
  Contacts: english('Contacts'),
  Shortcuts: english('Shortcuts'),
  Transcription: english('Transcription'),
}

const settingsTabs = (model: Model, h: Html.H<Message>) =>
  h.div
    .class('mb-2 flex shrink-0 flex-wrap gap-x-1 border-b border-tg-border')
    .attrs({ role: 'tablist', 'aria-label': t('Settings') })
    .children(
      SettingsTab.literals.map(tab => {
        const shown = tab === model.settingsTab
        return h.button
          .key(tab)
          .class(
            `cursor-pointer border-0 border-b-2 bg-transparent px-3 py-2 text-[14px] font-medium whitespace-nowrap ${shown ? 'border-tg-primary text-tg-primary' : 'border-transparent text-tg-muted'}`,
          )
          .attrs({
            type: 'button',
            role: 'tab',
            'aria-selected': shown ? 'true' : 'false',
          })
          .on('click', Message.ClickedSettingsTab({ tab }))
          .children(t(TAB_NAMES[tab]))
      }),
    )

/** Settings: the page's own, kept on this device, and the accounts. */

export const settingsDialog = (model: Model, h: Html.H<Message>) =>
  !model.settingsOpen
    ? null
    : h.div.class(dialogBackdrop).children(
        h.div
          .class(
            `${dialogClass} flex max-h-[calc(100dvh-2rem)] flex-col md:max-w-[28rem]`,
          )
          .attrs({
            role: 'dialog',
            'aria-modal': 'true',
            'aria-label': t('Settings'),
          })
          .children(
            h.div.class('mb-2 flex items-center justify-between').children(
              h.h2
                .class('m-0 text-[18px] font-semibold')
                .children(t('Settings')),
              h.button
                .class(
                  'flex size-9 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
                )
                .attrs({ type: 'button', 'aria-label': t('Close settings') })
                .on('click', Message.ClosedSettings())
                .children(closeIcon(h)),
            ),
            settingsTabs(model, h),
            h.div
              .class('-mx-2 min-h-0 overflow-y-auto overscroll-contain')
              .attrs({
                role: 'tabpanel',
                'aria-label': t(TAB_NAMES[model.settingsTab]),
              })
              .children(
                model.settingsTab === 'Accounts'
                  ? accountsPage(model, h)
                  : model.settingsTab === 'Contacts'
                    ? contactsSettings(model, h)
                    : model.settingsTab === 'Shortcuts'
                      ? shortcutsSettings(model, h)
                      : model.settingsTab === 'Transcription'
                        ? speechSettings(model, h)
                        : generalSettings(model, h),
              ),
          ),
      )

const generalSettings = (model: Model, h: Html.H<Message>) =>
  h.div.key('general').children(
    switchRow(
      ghostIcon(h),
      t('Ghost mode'),
      t(
        'No read receipts, typing or online status while you read. Sending a message still shows you online, as Telegram requires.',
      ),
      model.settings.ghost,
      Message.ToggledGhost(),
      h,
    ),
    switchRow(
      streamIcon(h),
      t('Streamer mode'),
      t(
        'Hides the app from screenshots and screen capture where the device allows it (the Android app).',
      ),
      model.settings.streamer,
      Message.ToggledStreamer(),
      h,
    ),
    model.androidApp
      ? switchRow(
          bellIcon(h),
          t('Native notifications'),
          t(
            "Through Google's push service (FCM), as the official apps get them, for the networks that send it; the others keep using UnifiedPush (Sunup).",
          ),
          model.settings.nativePush === true,
          Message.ToggledNativePush(),
          h,
        )
      : null,
    quickReactionSetting(model, h),
    cloneHint(model, h),
    model.androidApp
      ? switchRow(
          bellIcon(h),
          t('Stay connected to WhatsApp'),
          t(
            'WhatsApp sends this app no pushes, so the app stays connected by itself while it is closed and shows new messages. What that costs in battery is not measured yet. Off, it looks about every 15 minutes.',
          ),
          model.settings.stayConnected !== false,
          Message.ToggledStayConnected({ network: 'whatsapp' }),
          h,
        )
      : null,
    model.androidApp
      ? switchRow(
          bellIcon(h),
          t('Stay connected to Messenger'),
          t(
            'Messenger sends this app no notifications for encrypted chats, and most of its chats are. While this is off and the app is closed, you hear of a message there only when you open the app. On, the app stays connected by itself while it is closed and shows new messages. What that costs in battery is not measured yet.',
          ),
          model.settings.stayMessenger === true,
          Message.ToggledStayConnected({ network: 'messenger' }),
          h,
        )
      : null,
    desktopSection(model, h),
    // The apps show notifications of their own (Android).
    model.inApp
      ? null
      : switchRow(
          bellIcon(h),
          t('Notifications'),
          t(
            'Shows new messages while this site is closed. The browser asks for permission first.',
          ),
          model.settings.notify === true,
          Message.ToggledNotifications(),
          h,
        ),
    languageSettings(model, h),
    lookSettings(model, h),
    storyBarSetting(model, h),
    appLockSettings(model, h),
    autoLoadSettings(model, h),
    switchRow(
      downloadIcon(h),
      t('Download all chats in the background'),
      t(
        "Keeps every chat's messages on this device, a chat at a time and slowly. Nothing is marked as read.",
      ),
      model.settings.download === true,
      Message.ToggledBackgroundDownload(),
      h,
    ),
    model.settings.download === true
      ? h.div
          .class('pb-1 pl-[3.25rem] pr-3 text-[13px] text-tg-muted')
          .attrs({
            role: 'status',
            'aria-label': t('Background download'),
          })
          .children(
            model.accounts.map(account =>
              h.p
                .key(account.id)
                .class('m-0')
                .children(
                  model.accounts.length > 1
                    ? `${account.title}: ${backfillLabel(model.backfill[account.id])}`
                    : backfillLabel(model.backfill[account.id]),
                ),
            ),
          )
      : null,
  )

/** Where an account's background download is, for Settings. */
export const backfillLabel = (status: BackfillStatus | undefined): string => {
  if (status === undefined) {
    return t('Starting…')
  }
  const count = tCount(
    status.total,
    '{done} of {count} chat',
    '{done} of {count} chats',
    { done: status.done },
  )
  if (status.finished) {
    return status.done === status.total
      ? tCount(
          status.total,
          'All {count} chats downloaded',
          'All {count} chats downloaded',
        )
      : t('Downloaded {count}', { count })
  }
  if (status.wait > 0) {
    return t('Downloaded {count} · waiting {wait} s, as Telegram asked', {
      count,
      wait: status.wait,
    })
  }
  return status.current === ''
    ? t('Downloaded {count}', { count })
    : t('Downloaded {count} · {current}', { count, current: status.current })
}

/** The popup's line: how many messages, of about how many. */
export const firstLoadLabel = (loaded: number, total: number): string =>
  total > 0 && loaded <= total
    ? t('Loading messages… {loaded} of about {total}', { loaded, total })
    : t('Loading messages… {loaded}', { loaded })

/**
 * "Go to the first message" while the chat's history loads, once that takes
 * a while: how far it is, and Cancel.
 */
export const firstLoadDialog = (model: Model, h: Html.H<Message>) =>
  Option.match(
    Option.filter(model.firstLoad, load => load.shown),
    {
      onNone: () => null,
      onSome: ({ loaded, total, wait }) => {
        const known = total > 0 && loaded <= total
        return h.div.class(dialogBackdrop).children(
          h.div
            .class(dialogClass)
            .attrs({
              role: 'dialog',
              'aria-modal': 'true',
              'aria-label': t('Going to the first message'),
            })
            .children(
              h.h2
                .class('m-0 mb-2 text-[18px] font-semibold')
                .children(t('Going to the first message')),
              h.p
                .class('m-0 mb-3 text-[14px]')
                .attr('role', 'status')
                .children(firstLoadLabel(loaded, total)),
              h.div
                .class('h-1.5 overflow-hidden rounded-full bg-tg-hover')
                .attrs({
                  role: 'progressbar',
                  'aria-label': t('Messages loaded'),
                  'aria-valuemin': '0',
                  'aria-valuenow': String(loaded),
                  ...(known ? { 'aria-valuemax': String(total) } : {}),
                })
                .children(
                  h.div
                    .class(
                      `h-full rounded-full bg-tg-primary transition-[width]${known ? '' : ' animate-skeleton-pulse motion-reduce:animate-none'}`,
                    )
                    .style({
                      width: known
                        ? `${String(Math.round((loaded / total) * 100))}%`
                        : '100%',
                    }),
                ),
              wait > 0
                ? h.p.class('m-0 mt-2 text-[13px] text-tg-muted').children(
                    t('Telegram asked to wait {wait} s before more.', {
                      wait: String(wait),
                    }),
                  )
                : null,
              h.div
                .class('mt-3 flex justify-end')
                .children(
                  h.button
                    .class(primaryButton)
                    .attrs({ type: 'button' })
                    .on('click', Message.ClickedCancelFirstLoad())
                    .children(t('Cancel')),
                ),
            ),
        )
      },
    },
  )

/** A short note at the top of the page; a tap dismisses it. */
export const noticeToast = (model: Model, h: Html.H<Message>) => {
  if (model.notice === '') {
    return null
  }
  const look =
    'animate-menu-in fixed bottom-24 left-1/2 z-110 w-max max-w-[calc(100%-2rem)] -translate-x-1/2 rounded-tg-menu border-0 bg-[rgba(0,0,0,0.78)] text-[14px] text-white'
  return undoable(model) === undefined
    ? h.button
        .key('notice')
        .class(`${look} cursor-pointer px-4 py-2`)
        .attrs({ type: 'button', role: 'status' })
        .on('click', Message.DismissedNotice())
        .children(model.notice)
    : h.div
        .key('undo')
        .class(`${look} flex items-center gap-1 py-1 pr-1 pl-4`)
        .attr('role', 'status')
        .children(
          h.span.children(model.notice),
          h.button
            .class(
              'cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-1.5 text-[14px] font-semibold text-[#8ec5ff] hover:bg-white/10',
            )
            .attrs({ type: 'button' })
            .on('click', Message.ClickedUndo())
            .children(t('Undo')),
        )
}

/**
 * What went wrong, over everything, under the header so that it hides no
 * name; on a phone's chat list, whose folders are there, at the bottom. It
 * goes by itself, or with its cross. On a login page it stays.
 */
export const errorBanner = (
  model: Model,
  h: Html.H<Message>,
  stays: boolean,
) =>
  model.error === ''
    ? null
    : h.div
        .class(
          `tg-error fixed left-1/2 z-110 flex w-max max-w-[calc(100%-2rem)] -translate-x-1/2 items-center gap-2 rounded-tg-menu bg-[#3a2428] py-1.5 text-sm text-[#ffb4b4] ${
            stays
              ? 'top-3 px-4'
              : `top-[4.75rem] pr-1.5 pl-4${
                  Option.isNone(model.maybeOpenChatId)
                    ? ' max-md:top-auto max-md:bottom-4'
                    : ''
                }`
          }`,
        )
        .children(
          h.p
            .attr('role', 'alert')
            .class('m-0 py-0.5 [overflow-wrap:anywhere]')
            .children(model.error),
          stays
            ? null
            : h.button
                .class(
                  'flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-[#ffb4b4] hover:bg-white/10 [&_svg]:size-4',
                )
                .attrs({ type: 'button', 'aria-label': t('Dismiss') })
                .on('click', Message.DismissedError())
                .children(closeIcon(h)),
        )

/** The connection to Telegram while it is not ready, as its apps show it. */
export const connectionStatus = (model: Model, h: Html.H<Message>) => {
  const line = connectionLine(model)
  if (line === undefined) {
    return null
  }
  const { text, ended } = line
  return h.div
    .class(
      'tg-connection flex items-center justify-center gap-2 px-3 py-1 text-center text-[13px] font-medium text-tg-muted',
    )
    .attrs({
      role: 'status',
      'aria-label': t('Connection'),
      'aria-live': 'polite',
    })
    .children(
      ended
        ? null
        : h.span
            .class(
              'size-3.5 animate-spin-slow rounded-full border-2 border-tg-muted border-t-transparent motion-reduce:animate-none',
            )
            .attr('aria-hidden', 'true'),
      text,
    )
}

const titleOf = (model: Model, chatId: string | undefined): string =>
  chatId === undefined
    ? ''
    : (model.accounts
        .flatMap(account => account.chats)
        .find(chat => chat.id === chatId)?.title ?? '')

/** Who and what the composer answers, or the message it edits. */
export const composerBar = (model: Model, chat: Chat, h: Html.H<Message>) => {
  const editing = Option.getOrUndefined(
    Option.filter(model.editing, edit => edit.chatId === chat.id),
  )
  const reply = Option.getOrUndefined(
    Option.filter(model.reply, current => current.chatId === chat.id),
  )
  const target = editing ?? reply
  if (target === undefined) {
    return null
  }
  const line = lineIn(
    model,
    (editing === undefined ? reply?.from : undefined) ?? chat.id,
    target.messageId,
  )
  const quote = editing === undefined ? reply?.quote : undefined
  const name =
    editing !== undefined
      ? t('Edit message')
      : line === undefined
        ? t('Reply')
        : line.mine
          ? t('Reply to yourself')
          : t('Reply to {name}', {
              name:
                line.sender?.name || titleOf(model, reply?.from) || chat.title,
            })
  return h.div
    .class(
      'tg-composer-bar mx-auto flex w-[calc(100%-1.5rem)] max-w-[calc(var(--tg-column)+1rem)] items-center gap-2 rounded-t-tg-bar bg-tg-panel px-3 pt-2 pb-1 md:w-[calc(100%-2rem)]',
    )
    .attrs({
      role: 'status',
      'aria-label': editing === undefined ? t('Replying') : t('Editing'),
      'data-no-swipe': '',
    })
    .children(
      h.span
        .class('flex shrink-0 text-tg-primary')
        .children(editing === undefined ? replyIcon(h) : editIcon(h)),
      (editing === undefined &&
      reply !== undefined &&
      hasReplyDialog(model, reply)
        ? h.button
            .attrs({ type: 'button', 'aria-label': t('Reply options') })
            .on('click', Message.OpenedReplyDialog())
        : h.div
      )
        .class(
          'min-w-0 flex-1 border-0 border-l-2 border-solid border-tg-primary bg-transparent p-0 pl-2 text-left',
        )
        .children(
          h.div
            .class('truncate text-[14px] font-semibold text-tg-primary')
            .children(name),
          h.div
            .class('truncate text-[14px] text-tg-muted')
            .children(
              ...(quote !== undefined
                ? emojiText(`“${quote.text}”`, h)
                : line === undefined
                  ? []
                  : emojiText(previewText(line), h)),
            ),
        ),
      h.button
        .class(
          'flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
        )
        .attrs({
          type: 'button',
          'aria-label':
            editing === undefined ? t('Cancel reply') : t('Cancel editing'),
        })
        .on(
          'click',
          editing === undefined
            ? Message.ClickedCancelReply()
            : Message.ClickedCancelEdit(),
        )
        .children(closeIcon(h)),
    )
}

/** A line as one row of text: its text, or what its media is. */
const previewText = (line: ChatLine): string => {
  if (line.text !== '') {
    return veiled(shownText(line), line.entities)
  }
  switch (line.media?.kind) {
    case 'photo':
      return t('Photo')
    case 'video':
      return t('Video')
    case 'animation':
      return 'GIF'
    case 'sticker':
      return t('{emoji} Sticker', { emoji: line.media.name })
    case 'voice':
      return t('Voice message')
    case 'videoNote':
      return t('Video message')
    case 'audio':
      return line.media.name || t('Audio')
    case 'document':
      return line.media.name || t('File')
    case undefined:
      return line.poll !== undefined
        ? line.poll.question
        : line.location !== undefined
          ? t('Location')
          : line.contacts !== undefined
            ? t('Contact')
            : ''
  }
}

export { previewText }

export const ChatSearchField = Html.ref('ChatSearchField', 'input')

/** Search in the open chat: the query, where the results are, up and down. */
export const chatSearchBar = (model: Model, chat: Chat, h: Html.H<Message>) => {
  if (model.headerTool !== 'Search') {
    return null
  }
  const search = model.chatSearch
  const results = search.chatId === chat.id ? search.results : []
  // With "from:" a member's messages count without words; the member
  // picker counts nothing.
  const picking = search.picking === true
  const firstMember = pickerMembers(model)[0]
  const words = search.query.trim()
  // What is typed has been searched for, here.
  const current =
    search.chatId === chat.id &&
    search.searched === chatSearchKey(words, search.sender)
  const whole = canInChat(model, chat.id, 'wholeSearch')
  const count =
    picking || (words === '' && search.sender === undefined)
      ? ''
      : !current && words !== '' && canInChat(model, chat.id, 'searchOnEnter')
        ? t('Press Enter')
        : search.status === 'Loading'
          ? t('Searching…')
          : search.status === 'Failed'
            ? t('Could not search')
            : results.length === 0 && search.status === 'Done'
              ? whole
                ? t('No results')
                : t('No results on this device')
              : results.length === 0
                ? ''
                : t('{at} of {all}', {
                    at: search.index + 1,
                    all: results.length,
                  })
  // Keyed: the "from:" chip and the member picker come and go before and
  // after the field, which must keep its focus.
  return h.div
    .class(
      'tg-chat-search relative z-20 mx-auto mt-1 flex w-[calc(100%-1rem)] max-w-(--tg-column) items-center gap-1 rounded-tg-bar bg-tg-panel px-2 py-1 shadow-tg-edge md:w-[calc(100%-2rem)]',
    )
    .attrs({ role: 'search', 'data-no-swipe': '' })
    .children(
      h.span
        .key('icon')
        .class('flex shrink-0 pl-1 text-tg-muted')
        .children(searchIcon(h)),
      senderControl(model, chat, h),
      h.input
        .key('query')
        .ref(ChatSearchField)
        .class(
          // No cross of the browser's own: Close search is beside it.
          'min-w-0 flex-1 bg-transparent px-2 py-1.5 text-[15px] text-tg-text outline-none placeholder:text-tg-muted pointer-coarse:text-[16px] [&::-webkit-search-cancel-button]:hidden',
        )
        .attrs({
          type: 'search',
          placeholder: picking
            ? t('Search members')
            : whole
              ? t('Search this chat')
              : t('Search on this device'),
          'aria-label': picking ? t('Search members') : t('Search messages'),
        })
        .value(search.query)
        .on('input', ({ value }) => Message.UpdatedChatQuery({ value }))
        .on('keydown', ({ key, shift }) =>
          key !== 'Enter'
            ? undefined
            : picking
              ? firstMember === undefined
                ? undefined
                : Message.ChoseSearchSender({ sender: firstMember })
              : current && search.status !== 'Failed'
                ? Message.SteppedChatResult({ step: shift ? -1 : 1 })
                : Message.ChatSearchPaused({
                    chatId: chat.id,
                    query: search.query,
                    entered: true,
                  }),
        ),
      h.span
        .key('count')
        .class('shrink-0 px-1 text-[13px] text-tg-muted tabular-nums')
        .attr('role', 'status')
        .children(count),
      // A day to go to (finder.ts).
      canInChat(model, chat.id, 'jumpToDate')
        ? h.label
            .key('day')
            .class(
              'relative flex size-8 shrink-0 cursor-pointer items-center justify-center overflow-hidden rounded-tg-round text-tg-muted hover:bg-tg-hover',
            )
            .children(
              dayIcon(h),
              h.input
                .class('tg-day-input absolute inset-0 cursor-pointer opacity-0')
                .attrs({ type: 'date', 'aria-label': t('Go to a day') })
                .on('change', ({ value }) =>
                  Message.ChoseDay({ chatId: chat.id, value }),
                ),
            )
        : null,
      canInChat(model, chat.id, 'searchFilters')
        ? h.button
            .key('filters')
            .class(
              'flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
            )
            .attrs({ type: 'button', 'aria-label': t('More search options') })
            .on('click', Message.ClickedFinder({ chatId: chat.id }))
            .children(filterIcon(h))
        : null,
      h.button
        .class(
          'flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover disabled:opacity-40',
        )
        .key('older')
        .attrs({ type: 'button', 'aria-label': t('Older result') })
        .disabled(search.index + 1 >= results.length)
        .on('click', Message.SteppedChatResult({ step: 1 }))
        .children(upIcon(h)),
      h.button
        .key('newer')
        .class(
          'flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover disabled:opacity-40',
        )
        .attrs({ type: 'button', 'aria-label': t('Newer result') })
        .disabled(search.index <= 0)
        .on('click', Message.SteppedChatResult({ step: -1 }))
        .children(downIcon(h)),
      h.button
        .class(
          'flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
        )
        .key('close')
        .attrs({ type: 'button', 'aria-label': t('Close search') })
        .on('click', Message.ClickedHeaderSearch())
        .children(closeIcon(h)),
      memberPicker(model, h),
    )
}

/** The open chat's header while messages are picked: count and actions. */
export const selectionHeader = (
  model: Model,
  chat: Chat,
  h: Html.H<Message>,
) => {
  const selection = Option.getOrUndefined(
    Option.filter(model.selection, current => current.chatId === chat.id),
  )
  if (selection === undefined) {
    return null
  }
  const count = selection.ids.length
  return h.header
    .class(
      'tg-header relative z-30 flex h-14 w-full shrink-0 items-center gap-2 bg-tg-panel px-2 text-tg-text shadow-tg-edge md:mx-auto md:mt-(--tg-bar-gap) md:w-[calc(100%-2*var(--tg-bar-side))] md:max-w-(--tg-bar-width) md:rounded-tg-header',
    )
    .attrs({ 'aria-label': t('Selected messages') })
    .children(
      h.button
        .class(
          'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-tg-round border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
        )
        .attrs({ type: 'button', 'aria-label': t('Cancel selection') })
        .on('click', Message.ClickedCancelSelection())
        .children(closeIcon(h)),
      h.div
        .class('min-w-0 flex-1 truncate text-[16px] font-semibold')
        .attr('role', 'status')
        .children(
          tCount(count, '{count} message', '{count} messages##selected'),
        ),
      h.button
        .class(
          'flex h-9 shrink-0 cursor-pointer items-center gap-1.5 rounded-tg-pill border-0 bg-transparent px-3 text-[14px] font-semibold text-tg-primary hover:bg-tg-hover',
        )
        .attrs({ type: 'button', 'aria-label': t('Forward selected') })
        .on(
          'click',
          Message.ClickedForward({
            chatId: chat.id,
            messageIds: selection.ids,
          }),
        )
        .children(forwardIcon(h), t('Forward')),
      h.button
        .class(
          'flex h-9 shrink-0 cursor-pointer items-center gap-1.5 rounded-tg-pill border-0 bg-transparent px-3 text-[14px] font-semibold text-tg-danger hover:bg-tg-hover',
        )
        .attrs({ type: 'button', 'aria-label': t('Delete selected') })
        .on(
          'click',
          Message.ClickedDelete({ chatId: chat.id, messageIds: selection.ids }),
        )
        .children(trashIcon(h), t('Delete')),
    )
}
