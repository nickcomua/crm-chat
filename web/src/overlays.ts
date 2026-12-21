/**
 * What opens over the chat shell: a message's context menu (with its
 * reactions), the delete dialog, the forward picker, a chat row's menu, the
 * composer's emoji and sticker panel, a sticker pack, settings and notices.
 * Also the bars the open chat adds: replying or editing above the composer,
 * the search bar under the header, and the header in selection mode.
 */
import * as Option from 'effect/Option'
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import { accountName, accountsPage } from './accountManager'
import { SettingsTab } from './accountManagerSchema'
import { connectionLine } from './accountTrouble'
import {
  type BackfillStatus,
  type ChatLine,
  faceFor,
  fileKey,
} from './chatFace'
import { cloneHint } from './cloneLogin'
import { isExtra } from './duplicates'
import { emojiSections } from './emoji'
import type { Chat } from './generated/core'
import {
  archiveIcon,
  bellIcon,
  bellOffIcon,
  closeIcon,
  copyIcon,
  downIcon,
  downloadIcon,
  editIcon,
  forwardIcon,
  ghostIcon,
  infoIcon,
  moonIcon,
  musicIcon,
  pinIcon,
  replyIcon,
  searchIcon,
  selectIcon,
  stickerIcon,
  streamIcon,
  timerIcon,
  translateIcon,
  trashIcon,
  unpinIcon,
  unreadIcon,
  upIcon,
} from './icons'
import { desktopSection, isSnoozed } from './later'
import { musicLinkOf } from './library'
import { isMusic } from './libraryUpdates'
import { type Model, isServerId, lineIn } from './main'
import { animatedSticker, avatar } from './mediaView'
import { Message } from './message'
import { accountOfChat, canHere, canInChat } from './networks'
import { canStopPoll, retractIcon, stopPollIcon } from './pollView'
import { emojiText, veiled } from './richText'
import {
  memberPicker,
  pickerMembers,
  senderControl,
  senderOf,
} from './senderSearch'
import { SIDE_SCROLL } from './sideScroll'
import type { StickerItem } from './telegram'

const menuClass =
  'animate-menu-in rounded-xl bg-tg-menu py-1.5 text-tg-text shadow-[0_0.25rem_1rem_rgba(0,0,0,0.35)] backdrop-blur-[12px]'

const menuItemClass =
  'mx-[0.3rem] flex w-[calc(100%-0.6rem)] cursor-pointer items-center gap-[1.1rem] rounded-lg border-0 bg-transparent px-3 py-[0.45rem] text-left text-[14px] font-medium text-tg-text hover:bg-tg-hover disabled:opacity-50'

const backdropClass =
  'fixed inset-0 z-90 cursor-default border-0 bg-transparent'

const dialogBackdrop =
  'fixed inset-0 z-100 flex items-center justify-center bg-black/45 p-4'

const dialogClass =
  'animate-menu-in w-full max-w-[24rem] rounded-2xl bg-tg-panel p-4 text-tg-text shadow-[0_0.25rem_1.5rem_rgba(0,0,0,0.4)]'

const primaryButton =
  'cursor-pointer rounded-lg border-0 bg-transparent px-3 py-2 text-[14px] font-semibold uppercase text-tg-primary hover:bg-tg-hover disabled:opacity-50'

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
        .class(`flex shrink-0 ${danger ? 'text-tg-danger' : 'text-tg-muted'}`)
        .children(icon),
      h.span.children(label),
    )

/** A menu at a point, kept on screen. */
const placed = (x: number, y: number, width: string, height: string) => ({
  left: `min(${Math.round(x)}px, calc(100vw - ${width} - 0.5rem))`,
  top: `min(${Math.round(y)}px, calc(100dvh - ${height} - 0.5rem))`,
})

// Offered while Telegram's list for the chat loads.
const QUICK_REACTIONS = ['👍', '❤', '🔥', '🥰', '👏', '😁', '🤔', '😢'] as const

/**
 * A message's menu, as Telegram's: reactions on top, then Reply, Edit,
 * Copy, Translate, Save, Forward, Select and Delete, as Telegram allows
 * them for the message.
 */
export const messageMenu = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.messageMenu)) {
    return null
  }
  const { chatId, messageId, x, y, actions } = model.messageMenu.value
  const line = lineIn(model, chatId, messageId)
  if (line === undefined) {
    return null
  }
  const loaded = Option.getOrUndefined(actions)
  const chat = model.accounts
    .find(account => account.id === model.selectedAccountId)
    ?.chats.find(known => known.id === chatId)
  const reactions = loaded?.reactions ?? QUICK_REACTIONS
  const canReply = loaded?.canReply ?? chat?.kind !== 'Channel'
  const canEdit =
    loaded?.canEdit ??
    (line.mine && (line.media === undefined || line.media.kind !== 'sticker'))
  const canDelete =
    loaded === undefined || loaded.canDeleteForAll || loaded.canDeleteForSelf
  const canForward = loaded?.canForward ?? true
  const canSave = line.media !== undefined && (loaded?.canSave ?? true)
  const canTranslate =
    line.text !== '' && !line.mine && (loaded?.canTranslate ?? true)
  const sender = senderOf(model, chatId, line)
  const musicLink = musicLinkOf(line)
  return h.div.children(
    h.button
      .class(backdropClass)
      .attrs({ type: 'button', 'aria-label': 'Close menu', tabindex: '-1' })
      .on('click', Message.ClosedMessageMenu())
      .on('contextmenu', Message.ClosedMessageMenu(), { preventDefault: true }),
    h.div
      .class(`${menuClass} fixed z-100 w-[14.5rem]`)
      .style(placed(x, y, '14.5rem', '30rem'))
      .attrs({
        role: 'menu',
        'aria-label': 'Message menu',
        // Busy until Telegram says what the message allows.
        'aria-busy':
          Option.isNone(actions) && isServerId(messageId) ? 'true' : 'false',
      })
      .children(
        reactions.length === 0 || line.deleted === true
          ? null
          : h.div
              .class(
                `flex gap-0.5 overflow-x-auto px-2 pt-0.5 pb-1.5 ${SIDE_SCROLL}`,
              )
              .attrs({ role: 'group', 'aria-label': 'React' })
              .children(
                ...reactions.slice(0, 8).map(emoji =>
                  h.button
                    .key(emoji)
                    .class(
                      `flex size-[2.1rem] shrink-0 cursor-pointer items-center justify-center rounded-full border-0 text-[1.3rem] hover:bg-tg-hover ${
                        (line.reactions ?? []).some(
                          r => r.emoji === emoji && r.chosen,
                        )
                          ? 'bg-tg-hover'
                          : 'bg-transparent'
                      }`,
                    )
                    .attrs({ type: 'button', 'aria-label': `React ${emoji}` })
                    .on(
                      'click',
                      Message.ClickedReaction({ chatId, messageId, emoji }),
                    )
                    .children(
                      ...emojiText(emoji, h, 'size-[1.5rem] object-contain'),
                    ),
                ),
              ),
        canReply && line.deleted !== true
          ? item(
              replyIcon(h),
              'Reply',
              Message.ClickedReply({ chatId, messageId }),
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
              'Edit',
              Message.ClickedEdit({ chatId, messageId }),
              h,
            )
          : null,
        // A poll: take the vote back; its author closes it (pollView.ts).
        line.poll?.revocable === true && line.deleted !== true
          ? item(
              retractIcon(h),
              'Retract vote',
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
              'Stop poll',
              Message.ClickedStopPoll({ chatId, messageId }),
              h,
            )
          : null,
        line.text === ''
          ? null
          : item(
              copyIcon(h),
              'Copy text',
              Message.ClickedCopyText({ chatId, messageId }),
              h,
            ),
        canTranslate
          ? item(
              translateIcon(h),
              Object.hasOwn(model.translations, `${chatId}/${messageId}`)
                ? 'Hide translation'
                : 'Translate',
              Message.ClickedTranslate({ chatId, messageId }),
              h,
            )
          : null,
        canSave
          ? item(
              downloadIcon(h),
              'Save to device',
              Message.ClickedSaveMedia({ chatId, messageId }),
              h,
            )
          : null,
        // The music library (library.ts): a message's song, or its link.
        canSave && isMusic(line.media)
          ? item(
              musicIcon(h),
              'Add to library',
              Message.ClickedKeepSong({ chatId, messageId }),
              h,
            )
          : null,
        musicLink === undefined
          ? null
          : item(
              musicIcon(h),
              'Add link to library',
              Message.ClickedKeepLink({ chatId, messageId, url: musicLink }),
              h,
            ),
        line.media?.kind === 'videoNote'
          ? item(
              searchIcon(h),
              'Open full screen',
              Message.ClickedRoundFullscreen({ chatId, messageId }),
              h,
            )
          : null,
        line.media?.kind === 'sticker' && line.media.setId !== undefined
          ? item(
              stickerIcon(h),
              'View sticker pack',
              Message.ClickedOpenPack({ setId: line.media.setId }),
              h,
            )
          : null,
        loaded?.canPin === true && line.deleted !== true
          ? item(
              line.pinned === true ? unpinIcon(h) : pinIcon(h),
              line.pinned === true ? 'Unpin' : 'Pin',
              Message.ClickedPinMessage({
                chatId,
                messageId,
                pinned: line.pinned !== true,
              }),
              h,
            )
          : null,
        canForward && line.deleted !== true
          ? item(
              forwardIcon(h),
              'Forward',
              Message.ClickedForward({ chatId, messageIds: [messageId] }),
              h,
            )
          : null,
        isServerId(messageId) && line.deleted !== true
          ? item(
              timerIcon(h),
              'Remind me',
              Message.ClickedRemind({ chatId, messageId }),
              h,
            )
          : null,
        item(
          selectIcon(h),
          'Select',
          Message.ClickedSelect({ chatId, messageId }),
          h,
        ),
        // A group member's messages, in the in-chat search (senderSearch.ts).
        sender === undefined
          ? null
          : item(
              searchIcon(h),
              `Messages from ${sender.name}`,
              Message.ClickedMessagesFrom({ chatId, sender }),
              h,
            ),
        item(
          infoIcon(h),
          'Details',
          Message.ClickedDetails({ chatId, messageId }),
          h,
        ),
        canDelete && line.deleted !== true
          ? item(
              trashIcon(h),
              'Delete',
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
  const { chatId, messageIds, forAll, canForAll } = model.deleting.value
  const chat = model.accounts
    .find(account => account.id === model.selectedAccountId)
    ?.chats.find(known => known.id === chatId)
  const many = messageIds.length > 1
  return h.div.class(dialogBackdrop).children(
    h.div
      .class(dialogClass)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': many ? 'Delete messages' : 'Delete message',
      })
      .children(
        h.h2
          .class('m-0 mb-2 text-[18px] font-semibold')
          .children(
            many ? `Delete ${messageIds.length} messages` : 'Delete message',
          ),
        h.p
          .class('m-0 mb-3 text-[15px]')
          .children(
            many
              ? 'Are you sure you want to delete these messages?'
              : 'Are you sure you want to delete this message?',
          ),
        canForAll
          ? h.label
              .class('mb-2 flex cursor-pointer items-center gap-3 text-[15px]')
              .children(
                h.input
                  .class('size-[1.1rem] accent-[var(--tg-primary)]')
                  .attrs({ type: 'checkbox' })
                  .prop('checked', forAll)
                  .on('change', Message.ToggledDeleteForAll()),
                chat?.kind === 'Dialog'
                  ? `Also delete for ${chat.title}`
                  : 'Delete for everyone',
              )
          : null,
        h.div
          .class('flex justify-end gap-1')
          .children(
            h.button
              .class(primaryButton)
              .attrs({ type: 'button' })
              .on('click', Message.ClosedDeleteDialog())
              .children('Cancel'),
            h.button
              .class(`${primaryButton} text-tg-danger`)
              .attrs({ type: 'button' })
              .on('click', Message.ConfirmedDelete())
              .children('Delete'),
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
    .find(account => account.id === model.selectedAccountId)
    ?.chats.find(known => known.id === chatId)
  const kind = chat?.kind ?? 'Dialog'
  const title = chat?.title ?? ''
  const heading =
    kind === 'Group'
      ? 'Leave group'
      : kind === 'Channel'
        ? 'Leave channel'
        : 'Delete chat'
  const question =
    kind === 'Group' || kind === 'Channel'
      ? `Are you sure you want to leave ${title}?`
      : kind === 'Saved'
        ? 'Are you sure you want to delete all messages in Saved Messages?'
        : `Are you sure you want to delete the chat with ${title}?`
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
                `Also delete for ${title}`,
              )
          : null,
        h.div
          .class('flex justify-end gap-1')
          .children(
            h.button
              .class(primaryButton)
              .attrs({ type: 'button' })
              .on('click', Message.ClosedDeleteChatDialog())
              .children('Cancel'),
            h.button
              .class(`${primaryButton} text-tg-danger`)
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
  const action = gone ? 'Remove' : 'Log out'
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
              ? 'Are you sure you want to log out?'
              : twice
                ? `${name} was added twice. Remove this login? The other one stays, with its chats.`
                : gone
                  ? `Remove ${name} from this app? Its chats here go with it.`
                  : `Are you sure you want to log out of ${name}?`,
          ),
        h.div.class('flex justify-end gap-1').children(
          h.button
            .class(primaryButton)
            .attrs({ type: 'button' })
            .disabled(busy)
            .on('click', Message.ClosedLogOutDialog())
            .children('Cancel'),
          h.button
            .class(`${primaryButton} text-tg-danger`)
            .attrs({ type: 'button' })
            .disabled(busy)
            .on('click', Message.ConfirmedLogOut())
            .children(busy ? (gone ? 'Removing…' : 'Logging out…') : action),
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
const byOrder = (model: Model) => {
  const faces = new Map(model.faces.map(face => [face.id, face]))
  const key = (chat: Chat) => {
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

export { byOrder }

/** Picks the chat messages are forwarded to. */
export const forwardPicker = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.forward)) {
    return null
  }
  const { query, messageIds } = model.forward.value
  const needle = query.trim().toLowerCase()
  const chats = [
    ...(model.accounts.find(account => account.id === model.selectedAccountId)
      ?.chats ?? []),
  ]
    .filter(
      chat =>
        chat.kind !== 'Channel' &&
        (needle === '' || chat.title.toLowerCase().includes(needle)),
    )
    .sort(byOrder(model))
    // Saved Messages first, as in Telegram's picker.
    .sort((a, b) => Number(b.kind === 'Saved') - Number(a.kind === 'Saved'))
  return h.div.class(dialogBackdrop).children(
    h.div
      .class(`${dialogClass} flex max-h-[min(36rem,85dvh)] flex-col p-0`)
      .attrs({
        role: 'dialog',
        'aria-modal': 'true',
        'aria-label': 'Forward to',
      })
      .children(
        h.div
          .class('flex items-center gap-2 border-b border-tg-border px-3 py-2')
          .children(
            h.button
              .class(
                'flex size-9 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
              )
              .attrs({ type: 'button', 'aria-label': 'Close' })
              .on('click', Message.ClosedForward())
              .children(closeIcon(h)),
            h.div
              .class('flex-1 text-[16px] font-semibold')
              .children(
                messageIds.length > 1
                  ? `Forward ${messageIds.length} messages to…`
                  : 'Forward to…',
              ),
          ),
        h.input
          .class(
            'mx-3 my-2 rounded-full border-2 border-transparent bg-tg-hover px-4 py-[0.4rem] text-[15px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary pointer-coarse:text-[16px]',
          )
          .attrs({
            type: 'search',
            placeholder: 'Search',
            'aria-label': 'Search chats to forward to',
          })
          .value(query)
          .on('input', ({ value }) => Message.UpdatedForwardQuery({ value })),
        h.ul
          .class('m-0 min-h-0 flex-1 list-none overflow-y-auto p-0 px-1.5 pb-2')
          .children(
            ...(chats.length === 0
              ? [
                  h.li
                    .class('px-3 py-6 text-center text-[14px] text-tg-muted')
                    .children('No chats'),
                ]
              : chats.map(chat =>
                  h.li.key(chat.id).children(
                    h.button
                      .class(
                        'flex w-full cursor-pointer items-center gap-3 rounded-xl border-0 bg-transparent px-2.5 py-2 text-left text-tg-text hover:bg-tg-hover',
                      )
                      .attrs({
                        type: 'button',
                        'aria-label': `Forward to ${chat.title}`,
                      })
                      .on(
                        'click',
                        Message.ChoseForwardChat({ chatId: chat.id }),
                      )
                      .children(
                        avatar(model, chat, 'size-10 text-sm', h),
                        h.span
                          .class('truncate text-[15px] font-medium')
                          .children(chat.title),
                      ),
                  ),
                )),
          ),
      ),
  )
}

/** A chat row's menu: pin, archive, mute, mark read, snooze, remind me. */
export const chatMenu = (model: Model, h: Html.H<Message>) => {
  if (Option.isNone(model.chatMenu)) {
    return null
  }
  const { chatId, x, y } = model.chatMenu.value
  const face = faceFor(model.faces, chatId)
  const pinned = face.pinned === true
  const archived = face.archived === true
  const muted = face.muted === true
  const unread = face.unread > 0 || face.markedUnread === true
  // What the chat's network has (networks.ts).
  const items = [
    canInChat(model, chatId, 'pinChats')
      ? item(
          pinned ? unpinIcon(h) : pinIcon(h),
          pinned ? 'Unpin' : 'Pin',
          Message.ClickedPinChat({ chatId, pinned: !pinned }),
          h,
        )
      : null,
    canInChat(model, chatId, 'archive')
      ? item(
          archiveIcon(h),
          archived ? 'Unarchive' : 'Archive',
          Message.ClickedArchiveChat({ chatId, archived: !archived }),
          h,
        )
      : null,
    canInChat(model, chatId, 'mute')
      ? item(
          muted ? bellIcon(h) : bellOffIcon(h),
          muted ? 'Unmute' : 'Mute',
          Message.ClickedMuteChat({ chatId, muted: !muted }),
          h,
        )
      : null,
    canInChat(model, chatId, 'markUnread')
      ? item(
          unreadIcon(h),
          unread ? 'Mark as read' : 'Mark as unread',
          Message.ClickedMarkRead({ chatId, read: unread }),
          h,
        )
      : null,
    // On every network: these are kept on this device (later.ts).
    isSnoozed(model, chatId)
      ? item(bellIcon(h), 'Unsnooze', Message.ClickedUnsnooze({ chatId }), h)
      : item(moonIcon(h), 'Snooze', Message.ClickedSnooze({ chatId }), h),
    item(timerIcon(h), 'Remind me', Message.ClickedRemind({ chatId }), h),
  ]
  return h.div.children(
    h.button
      .class(backdropClass)
      .attrs({ type: 'button', 'aria-label': 'Close menu', tabindex: '-1' })
      .on('click', Message.ClosedChatMenu())
      .on('contextmenu', Message.ClosedChatMenu(), { preventDefault: true }),
    h.div
      .class(`${menuClass} fixed z-100 w-[13.5rem]`)
      .style(placed(x, y, '13.5rem', '17rem'))
      .attrs({ role: 'menu', 'aria-label': 'Chat actions' })
      .children(...items),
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
const stickerImage = (
  model: Model,
  sticker: StickerItem,
  h: Html.H<Message>,
) => {
  const animated = sticker.mime === 'application/x-tgsticker'
  const fileId =
    animated && sticker.thumbFileId !== undefined
      ? sticker.thumbFileId
      : sticker.fileId
  const url = model.files[fileKey(model.selectedAccountId, fileId)]
  if (url === undefined || url === '' || url === 'failed') {
    return h.span
      .class(
        'block size-full animate-skeleton-pulse rounded-xl bg-tg-hover motion-reduce:animate-none',
      )
      .children(
        animated && sticker.thumbFileId === undefined ? sticker.emoji : null,
      )
  }
  return sticker.mime === 'video/webm'
    ? h.video
        .class('block size-full object-contain')
        .attrs({ src: url, autoplay: '', loop: '', playsinline: '' })
        .prop('muted', true)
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
            'tg-sticker-choice aspect-square cursor-pointer rounded-xl border-0 bg-transparent p-1 hover:bg-tg-hover',
          )
          .attrs({ type: 'button', 'aria-label': `Sticker ${sticker.emoji}` })
          .on('click', Message.ClickedSticker({ sticker }))
          .children(
            playing
              ? playingSticker(model, sticker, h)
              : stickerImage(model, sticker, h),
          ),
      ),
    )

const tabClass = (active: boolean) =>
  `cursor-pointer rounded-full border-0 px-3 py-1 text-[14px] font-medium ${
    active
      ? 'bg-tg-primary text-tg-primary-text'
      : 'bg-transparent text-tg-muted hover:bg-tg-hover'
  }`

/**
 * The panel's emoji, as Telegram's: the ones used last, then all of
 * Apple's by section, a tab for each section.
 */
const emojiPicker = (model: Model, h: Html.H<Message>) => {
  const sections = [
    ...(model.recentEmoji.length === 0
      ? []
      : [{ name: 'Recent', icon: '🕒', emoji: model.recentEmoji }]),
    ...emojiSections,
  ]
  const shown =
    sections.find(section => section.name === model.emojiTab) ?? sections[0]
  return h.div.class('flex min-h-0 flex-1 flex-col').children(
    h.div
      .class(
        'tg-emoji-grid grid min-h-0 flex-1 grid-cols-[repeat(auto-fill,minmax(2.5rem,1fr))] content-start overflow-y-auto p-2',
      )
      .attrs({ role: 'group', 'aria-label': shown?.name ?? 'Emoji' })
      .children(
        ...(shown?.emoji ?? []).map(emoji =>
          h.button
            .key(emoji)
            .class(
              'flex aspect-square cursor-pointer items-center justify-center rounded-lg border-0 bg-transparent p-0 hover:bg-tg-hover',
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
      .attrs({ role: 'tablist', 'aria-label': 'Emoji sections' })
      .children(
        ...sections.map(section =>
          h.button
            .key(section.name)
            .class(
              `flex size-[2.25rem] shrink-0 cursor-pointer items-center justify-center rounded-lg border-0 p-0 ${
                section === shown ? 'bg-tg-hover' : 'bg-transparent opacity-60'
              }`,
            )
            .attrs({
              type: 'button',
              role: 'tab',
              'aria-label': section.name,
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
  const { stickers } = model
  const pack = stickers.packs.find(known => known.id === stickers.tab)
  const shown =
    stickers.tab === 'recent' ? stickers.recent : (pack?.stickers ?? [])
  return h.div
    .class(
      'mx-auto mb-2 flex h-[min(18rem,40dvh)] w-[calc(100%-1.5rem)] max-w-[calc(var(--tg-column)+1rem)] flex-col overflow-hidden rounded-xl bg-tg-panel shadow-[0_1px_3px_rgba(0,0,0,0.18)] md:w-[calc(100%-2rem)]',
    )
    .attrs({
      role: 'dialog',
      'aria-label': 'Emoji and stickers',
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
            .children('Emoji'),
          // Stickers where the chat's network has them (networks.ts).
          canHere(model, 'stickers')
            ? h.button
                .class(tabClass(model.composerTool === 'Stickers'))
                .attrs({
                  type: 'button',
                  role: 'tab',
                  'aria-selected':
                    model.composerTool === 'Stickers' ? 'true' : 'false',
                })
                .on('click', Message.ClickedComposerTab({ tab: 'Stickers' }))
                .children('Stickers')
            : null,
        ),
      model.composerTool === 'Emoji'
        ? emojiPicker(model, h)
        : h.div.class('flex min-h-0 flex-1 flex-col').children(
            stickers.status === 'Loaded'
              ? h.div
                  .class(
                    `flex shrink-0 gap-1 overflow-x-auto border-b border-tg-border px-2 py-1 ${SIDE_SCROLL}`,
                  )
                  .attrs({ role: 'tablist', 'aria-label': 'Sticker packs' })
                  .children(
                    h.button
                      .class(`${tabClass(stickers.tab === 'recent')} shrink-0`)
                      .attrs({
                        type: 'button',
                        role: 'tab',
                        'aria-label': 'Recent stickers',
                      })
                      .on('click', Message.ClickedStickerTab({ tab: 'recent' }))
                      .children('🕓'),
                    ...stickers.packs.map(known =>
                      h.button
                        .key(known.id)
                        .class(
                          `${stickers.tab === known.id ? 'bg-tg-hover' : 'bg-transparent'} size-9 shrink-0 cursor-pointer rounded-lg border-0 p-0.5`,
                        )
                        .attrs({
                          type: 'button',
                          role: 'tab',
                          'aria-label': known.title,
                          title: known.title,
                        })
                        .on(
                          'click',
                          Message.ClickedStickerTab({ tab: known.id }),
                        )
                        .children(
                          known.cover === undefined
                            ? known.title.slice(0, 1)
                            : stickerImage(model, known.cover, h),
                        ),
                    ),
                  )
              : null,
            h.div
              .class('min-h-0 flex-1 overflow-y-auto')
              .children(
                stickers.status === 'Loading' || stickers.status === 'Idle'
                  ? h.p
                      .class('m-0 p-4 text-center text-[14px] text-tg-muted')
                      .attr('role', 'status')
                      .children('Loading stickers…')
                  : stickers.status === 'Failed'
                    ? h.p
                        .class('m-0 p-4 text-center text-[14px] text-tg-muted')
                        .attr('role', 'alert')
                        .children('Could not load stickers')
                    : shown.length === 0
                      ? h.p
                          .class(
                            'm-0 p-4 text-center text-[14px] text-tg-muted',
                          )
                          .children(
                            stickers.tab === 'recent'
                              ? stickers.packs.length === 0
                                ? 'No stickers yet. Tap a sticker in a chat to add its pack.'
                                : 'No recent stickers'
                              : 'Loading stickers…',
                          )
                      : stickerGrid(model, shown, h),
              ),
          ),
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
        'aria-label': loaded === undefined ? 'Sticker pack' : loaded.title,
      })
      .children(
        h.div
          .class('flex items-center gap-2 border-b border-tg-border px-3 py-2')
          .children(
            h.button
              .class(
                'flex size-9 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
              )
              .attrs({ type: 'button', 'aria-label': 'Close' })
              .on('click', Message.ClosedPack())
              .children(closeIcon(h)),
            h.div
              .class('min-w-0 flex-1 truncate text-[16px] font-semibold')
              .children(loaded?.title ?? 'Sticker pack'),
          ),
        h.div.class('min-h-0 flex-1 overflow-y-auto').children(
          loaded === undefined
            ? h.p
                .class('m-0 p-6 text-center text-[14px] text-tg-muted')
                .attr('role', 'status')
                .children('Loading stickers…')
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
                  `w-full cursor-pointer rounded-xl border-0 px-4 py-2.5 text-[15px] font-semibold uppercase disabled:opacity-60 ${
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
                    ? `Remove ${loaded.stickers.length} stickers`
                    : `Add ${loaded.stickers.length} stickers`,
                ),
            ),
      ),
  )
}

export const switchRow = (
  icon: View.Input<Message>,
  label: string,
  detail: string,
  on: boolean,
  message: Message,
  h: Html.H<Message>,
) =>
  h.button
    .class(
      'flex w-full cursor-pointer items-center gap-4 rounded-xl border-0 bg-transparent px-3 py-2.5 text-left text-tg-text hover:bg-tg-hover',
    )
    .attrs({
      type: 'button',
      role: 'switch',
      'aria-checked': on ? 'true' : 'false',
      'aria-label': label,
    })
    .on('click', message)
    .children(
      h.span.class('flex shrink-0 text-tg-muted').children(icon),
      h.span
        .class('min-w-0 flex-1')
        .children(
          h.span.class('block text-[15px] font-medium').children(label),
          h.span.class('block text-[13px] text-tg-muted').children(detail),
        ),
      h.span
        .class(
          `relative h-[1.25rem] w-[2.2rem] shrink-0 rounded-full transition-colors ${on ? 'bg-tg-primary' : 'bg-tg-badge-muted'}`,
        )
        .attr('aria-hidden', 'true')
        .children(
          h.span.class(
            `absolute top-[2px] size-4 rounded-full bg-white shadow transition-[left] ${on ? 'left-[1.05rem]' : 'left-[2px]'}`,
          ),
        ),
    )

const settingsTabs = (model: Model, h: Html.H<Message>) =>
  h.div
    .class('mb-2 flex shrink-0 gap-1 border-b border-tg-border')
    .attrs({ role: 'tablist', 'aria-label': 'Settings' })
    .children(
      SettingsTab.literals.map(tab => {
        const shown = tab === model.settingsTab
        return h.button
          .key(tab)
          .class(
            `cursor-pointer border-0 border-b-2 bg-transparent px-3 py-2 text-[14px] font-medium ${shown ? 'border-tg-primary text-tg-primary' : 'border-transparent text-tg-muted'}`,
          )
          .attrs({
            type: 'button',
            role: 'tab',
            'aria-selected': shown ? 'true' : 'false',
          })
          .on('click', Message.ClickedSettingsTab({ tab }))
          .children(tab)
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
            'aria-label': 'Settings',
          })
          .children(
            h.div
              .class('mb-2 flex items-center justify-between')
              .children(
                h.h2
                  .class('m-0 text-[18px] font-semibold')
                  .children('Settings'),
                h.button
                  .class(
                    'flex size-9 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
                  )
                  .attrs({ type: 'button', 'aria-label': 'Close settings' })
                  .on('click', Message.ClosedSettings())
                  .children(closeIcon(h)),
              ),
            settingsTabs(model, h),
            h.div
              .class('-mx-2 min-h-0 overflow-y-auto overscroll-contain')
              .attrs({ role: 'tabpanel', 'aria-label': model.settingsTab })
              .children(
                model.settingsTab === 'Accounts'
                  ? accountsPage(model, h)
                  : generalSettings(model, h),
              ),
          ),
      )

const generalSettings = (model: Model, h: Html.H<Message>) =>
  h.div.key('general').children(
    switchRow(
      ghostIcon(h),
      'Ghost mode',
      'No read receipts, typing or online status while you read. Sending a message still shows you online, as Telegram requires.',
      model.settings.ghost,
      Message.ToggledGhost(),
      h,
    ),
    switchRow(
      streamIcon(h),
      'Streamer mode',
      'Hides the app from screenshots and screen capture where the device allows it (the Android app).',
      model.settings.streamer,
      Message.ToggledStreamer(),
      h,
    ),
    model.androidApp
      ? switchRow(
          bellIcon(h),
          'Native notifications',
          "Through Google's push service (FCM), as the official apps get them, for the networks that send it; the others keep using UnifiedPush (Sunup).",
          model.settings.nativePush === true,
          Message.ToggledNativePush(),
          h,
        )
      : null,
    cloneHint(model, h),
    desktopSection(model, h),
    // The apps show notifications of their own (Android).
    model.inApp
      ? null
      : switchRow(
          bellIcon(h),
          'Notifications',
          'Shows new messages while this site is closed. The browser asks for permission first.',
          model.settings.notify === true,
          Message.ToggledNotifications(),
          h,
        ),
    switchRow(
      downloadIcon(h),
      'Download all chats in the background',
      "Keeps every chat's messages on this device, a chat at a time and slowly. Nothing is marked as read.",
      model.settings.download === true,
      Message.ToggledBackgroundDownload(),
      h,
    ),
    model.settings.download === true
      ? h.div
          .class('pb-1 pl-[3.25rem] pr-3 text-[13px] text-tg-muted')
          .attrs({
            role: 'status',
            'aria-label': 'Background download',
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
    return 'Starting…'
  }
  const count = `${count3(status.done)} of ${count3(status.total)} chats`
  if (status.finished) {
    return status.done === status.total
      ? `All ${count3(status.total)} chats downloaded`
      : `Downloaded ${count}`
  }
  if (status.wait > 0) {
    return `Downloaded ${count} · waiting ${status.wait} s, as Telegram asked`
  }
  return status.current === ''
    ? `Downloaded ${count}`
    : `Downloaded ${count} · ${status.current}`
}

/** A count with thousands separators: 12,400. */
const count3 = (count: number): string => count.toLocaleString('en')

/** The popup's line: how many messages, of about how many. */
export const firstLoadLabel = (loaded: number, total: number): string =>
  total > 0 && loaded <= total
    ? `Loading messages… ${count3(loaded)} of about ${count3(total)}`
    : `Loading messages… ${count3(loaded)}`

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
              'aria-label': 'Going to the first message',
            })
            .children(
              h.h2
                .class('m-0 mb-2 text-[18px] font-semibold')
                .children('Going to the first message'),
              h.p
                .class('m-0 mb-3 text-[14px]')
                .attr('role', 'status')
                .children(firstLoadLabel(loaded, total)),
              h.div
                .class('h-1.5 overflow-hidden rounded-full bg-tg-hover')
                .attrs({
                  role: 'progressbar',
                  'aria-label': 'Messages loaded',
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
                ? h.p
                    .class('m-0 mt-2 text-[13px] text-tg-muted')
                    .children(
                      `Telegram asked to wait ${String(wait)} s before more.`,
                    )
                : null,
              h.div
                .class('mt-3 flex justify-end')
                .children(
                  h.button
                    .class(primaryButton)
                    .attrs({ type: 'button' })
                    .on('click', Message.ClickedCancelFirstLoad())
                    .children('Cancel'),
                ),
            ),
        )
      },
    },
  )

/** A short note at the top of the page; a tap dismisses it. */
export const noticeToast = (model: Model, h: Html.H<Message>) =>
  model.notice === ''
    ? null
    : h.button
        .class(
          'animate-menu-in fixed bottom-24 left-1/2 z-110 w-max max-w-[calc(100%-2rem)] -translate-x-1/2 cursor-pointer rounded-xl border-0 bg-[rgba(0,0,0,0.78)] px-4 py-2 text-[14px] text-white',
        )
        .attrs({ type: 'button', role: 'status' })
        .on('click', Message.DismissedNotice())
        .children(model.notice)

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
      'aria-label': 'Connection',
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
  const line = lineIn(model, chat.id, target.messageId)
  const name =
    editing !== undefined
      ? 'Edit message'
      : line === undefined
        ? 'Reply'
        : line.mine
          ? 'Reply to yourself'
          : `Reply to ${line.sender?.name || chat.title}`
  return h.div
    .class(
      'tg-composer-bar mx-auto flex w-[calc(100%-1.5rem)] max-w-[calc(var(--tg-column)+1rem)] items-center gap-2 rounded-t-xl bg-tg-panel px-3 pt-2 pb-1 md:w-[calc(100%-2rem)]',
    )
    .attrs({
      role: 'status',
      'aria-label': editing === undefined ? 'Replying' : 'Editing',
      'data-no-swipe': '',
    })
    .children(
      h.span
        .class('flex shrink-0 text-tg-primary')
        .children(editing === undefined ? replyIcon(h) : editIcon(h)),
      h.div
        .class('min-w-0 flex-1 border-l-2 border-tg-primary pl-2')
        .children(
          h.div
            .class('truncate text-[14px] font-semibold text-tg-primary')
            .children(name),
          h.div
            .class('truncate text-[14px] text-tg-muted')
            .children(
              ...(line === undefined ? [] : emojiText(previewText(line), h)),
            ),
        ),
      h.button
        .class(
          'flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
        )
        .attrs({
          type: 'button',
          'aria-label':
            editing === undefined ? 'Cancel reply' : 'Cancel editing',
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
    return veiled(line.text, line.entities)
  }
  switch (line.media?.kind) {
    case 'photo':
      return 'Photo'
    case 'video':
      return 'Video'
    case 'animation':
      return 'GIF'
    case 'sticker':
      return `${line.media.name} Sticker`
    case 'voice':
      return 'Voice message'
    case 'videoNote':
      return 'Video message'
    case 'audio':
      return line.media.name || 'Audio'
    case 'document':
      return line.media.name || 'File'
    case undefined:
      return ''
  }
}

export { previewText }

/** The chat's pinned message under its header; a tap goes there. */
export const pinnedBar = (model: Model, chat: Chat, h: Html.H<Message>) => {
  const line = model.pinnedBar[chat.id]
  if (line?.id === undefined) {
    return null
  }
  return h.button
    .class(
      'tg-pinned-bar relative z-20 mx-auto mt-1 flex w-[calc(100%-1rem)] max-w-(--tg-column) cursor-pointer items-center gap-2 rounded-xl border-0 bg-tg-panel px-3 py-1.5 text-left text-tg-text shadow-[0_1px_3px_rgba(0,0,0,0.18)] md:w-[calc(100%-2rem)]',
    )
    .attrs({
      type: 'button',
      'aria-label': `Pinned message: ${previewText(line)}`,
      'data-no-swipe': '',
    })
    .on(
      'click',
      Message.ClickedPinnedBar({ chatId: chat.id, messageId: line.id }),
    )
    .children(
      h.span.class('h-8 w-[2px] shrink-0 rounded bg-tg-primary'),
      h.span
        .class('min-w-0 flex-1')
        .children(
          h.span
            .class('block text-[13px] font-semibold text-tg-primary')
            .children('Pinned message'),
          h.span
            .class('block truncate text-[14px]')
            .children(...emojiText(previewText(line), h)),
        ),
      h.span.class('flex shrink-0 text-tg-muted').children(pinIcon(h)),
    )
}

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
  const count =
    picking || (search.query.trim() === '' && search.sender === undefined)
      ? ''
      : search.status === 'Loading'
        ? 'Searching…'
        : results.length === 0 && search.status === 'Done'
          ? 'No results'
          : results.length === 0
            ? ''
            : `${search.index + 1} of ${results.length}`
  // Keyed: the "from:" chip and the member picker come and go before and
  // after the field, which must keep its focus.
  return h.div
    .class(
      'tg-chat-search relative z-20 mx-auto mt-1 flex w-[calc(100%-1rem)] max-w-(--tg-column) items-center gap-1 rounded-xl bg-tg-panel px-2 py-1 shadow-[0_1px_3px_rgba(0,0,0,0.18)] md:w-[calc(100%-2rem)]',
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
        .class(
          'min-w-0 flex-1 bg-transparent px-2 py-1.5 text-[15px] text-tg-text outline-none placeholder:text-tg-muted pointer-coarse:text-[16px]',
        )
        .attrs({
          type: 'search',
          placeholder: picking ? 'Search members' : 'Search this chat',
          'aria-label': picking ? 'Search members' : 'Search messages',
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
              : Message.SteppedChatResult({ step: shift ? -1 : 1 }),
        ),
      h.span
        .key('count')
        .class('shrink-0 px-1 text-[13px] text-tg-muted tabular-nums')
        .attr('role', 'status')
        .children(count),
      h.button
        .class(
          'flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover disabled:opacity-40',
        )
        .key('older')
        .attrs({ type: 'button', 'aria-label': 'Older result' })
        .disabled(search.index + 1 >= results.length)
        .on('click', Message.SteppedChatResult({ step: 1 }))
        .children(upIcon(h)),
      h.button
        .key('newer')
        .class(
          'flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover disabled:opacity-40',
        )
        .attrs({ type: 'button', 'aria-label': 'Newer result' })
        .disabled(search.index <= 0)
        .on('click', Message.SteppedChatResult({ step: -1 }))
        .children(downIcon(h)),
      h.button
        .class(
          'flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
        )
        .key('close')
        .attrs({ type: 'button', 'aria-label': 'Close search' })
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
      'relative z-30 flex h-14 w-full shrink-0 items-center gap-2 bg-tg-panel px-2 text-tg-text shadow-[0_1px_3px_rgba(0,0,0,0.18)] md:mx-auto md:mt-2 md:w-[calc(100%-2rem)] md:max-w-(--tg-column) md:rounded-xl',
    )
    .attrs({ 'aria-label': 'Selected messages' })
    .children(
      h.button
        .class(
          'flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-tg-muted hover:bg-tg-hover',
        )
        .attrs({ type: 'button', 'aria-label': 'Cancel selection' })
        .on('click', Message.ClickedCancelSelection())
        .children(closeIcon(h)),
      h.div
        .class('min-w-0 flex-1 text-[16px] font-semibold')
        .attr('role', 'status')
        .children(count === 1 ? '1 message' : `${count} messages`),
      h.button
        .class(
          'flex h-9 shrink-0 cursor-pointer items-center gap-1.5 rounded-full border-0 bg-transparent px-3 text-[14px] font-semibold text-tg-primary hover:bg-tg-hover',
        )
        .attrs({ type: 'button', 'aria-label': 'Forward selected' })
        .on(
          'click',
          Message.ClickedForward({
            chatId: chat.id,
            messageIds: selection.ids,
          }),
        )
        .children(forwardIcon(h), 'Forward'),
      h.button
        .class(
          'flex h-9 shrink-0 cursor-pointer items-center gap-1.5 rounded-full border-0 bg-transparent px-3 text-[14px] font-semibold text-tg-danger hover:bg-tg-hover',
        )
        .attrs({ type: 'button', 'aria-label': 'Delete selected' })
        .on(
          'click',
          Message.ClickedDelete({ chatId: chat.id, messageIds: selection.ids }),
        )
        .children(trashIcon(h), 'Delete'),
    )
}
