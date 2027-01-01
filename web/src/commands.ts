import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { Command } from 'effect/ui'

import { sendAnySticker } from './across'
import { ChatChange } from './chatChange'
import {
  ChatLine,
  ForwardInfo,
  MediaKind,
  Reaction,
  SharedTab,
} from './chatFace'
import { historyFailed } from './historyFailure'
import { desktopNotified } from './laterClient'
import { Message } from './message'
import { StaysConnected } from './networks'
import {
  forget,
  forgetAccount as forgetSendsOf,
  keepSend,
} from './outgoingKept'
import { albumArgs, outgoingAlone, outgoingKey } from './outgoingSchema'
import { notSent, sendKey } from './pictureFailure'
import { cameAgain } from './pictureLog'
import {
  PushUnavailable,
  closeChatNotifications,
  disablePush,
  enablePush,
  forgetPush,
  registerPush,
  takeNotifiedChat,
} from './push'
/**
 * Commands for what a person does to messages and chats beyond sending:
 * reply, edit, delete, react, forward, translate, search, the chat list's
 * pins and archive, stickers, and the account's online status (typing
 * status is `typing.ts`).
 * Each calls the Telegram client (`telegram.ts`) and reports a Message.
 */
import { SendOptions } from './sendOptions'
import {
  ForwardTarget,
  StickerItem,
  cancelFirstMessage,
  chatProfile,
  customEmoji,
  deleteChat,
  deleteMessages,
  desktopFailure,
  editMessage,
  firstMessage,
  forwardTarget,
  inApp,
  kindForFile,
  lineFrom,
  loadAround,
  loadNewer,
  messageActions,
  moreChats,
  networkChanged,
  openContent,
  openLink,
  pinnedMessage,
  react,
  recentStickers,
  removeConnection,
  saveToDevice,
  savedTopicMessages,
  savedTopics,
  searchChatMessages,
  searchChats,
  searchMessages,
  sendAlbum,
  setArchived,
  setAutoDelete,
  setChatRead,
  setMessagePinned,
  setMuted,
  setOnline,
  setPinned,
  setStickerPackInstalled,
  sharedCounts,
  sharedMedia,
  showable,
  stickerPack,
  stickerPacks,
  translateMessage,
  tryAgain,
} from './telegram'
import { forgetTextsOf } from './unsentTexts'
import { t } from './words'

const quietly = {
  onSuccess: () => Message.CompletedQuietly(),
  onFailure: () => Message.CompletedQuietly(),
}

/** A failure the person should see, as the page's error line. */
const failure = (error: { readonly cause?: unknown }) =>
  Message.FailedAction({ error: desktopFailure(error.cause) })

export const LoadAround = Command.make(
  'LoadAround',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
      // Where the unread messages begin, not a message to show.
      unread: Schema.optional(Schema.Boolean),
    },
  },
  ({ accountId, chatId, messageId, unread }) =>
    Effect.tryPromise(() => loadAround(accountId, chatId, messageId)).pipe(
      Effect.match({
        onSuccess: messages =>
          Message.LoadedAround({
            id: chatId,
            messageId,
            lines: messages.map(lineFrom).filter(showable),
            oldestId: messages[0]?.id,
            // Whether newer messages follow is learnt by paging on: the
            // first empty page joins the thread to the newest again.
            newest: false,
            ...(unread === true ? { unread } : {}),
          }),
        onFailure: () => Message.FailedAround({ id: chatId, messageId }),
      }),
    ),
)

/**
 * Downloads a chat's whole history to this device (TDLib's database) and
 * finds its first message. A cancelled load ("CANCELLED") fails too; the
 * page has already let it go.
 */
export const FirstMessage = Command.make(
  'FirstMessage',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => firstMessage(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: messageId =>
          Message.FoundFirstMessage({
            chatId,
            ...(messageId === undefined ? {} : { messageId }),
          }),
        onFailure: error =>
          Message.FailedFirstMessage({
            chatId,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

export const CancelFirstMessage = Command.make(
  'CancelFirstMessage',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => cancelFirstMessage(accountId, chatId)).pipe(
      Effect.match(quietly),
    ),
)

/**
 * The thread from a chat's first message on: the history after it, from
 * this device, with nothing older to page to.
 */
export const LoadStart = Command.make(
  'LoadStart',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() => loadAround(accountId, chatId, messageId)).pipe(
      Effect.match({
        onSuccess: messages =>
          Message.LoadedAround({
            id: chatId,
            messageId,
            lines: messages.map(lineFrom).filter(showable),
            oldestId: messages[0]?.id,
            newest: false,
            start: true,
          }),
        onFailure: error =>
          Message.FailedHistory({ id: chatId, ...historyFailed(error.cause) }),
      }),
    ),
)

export const LoadNewer = Command.make(
  'LoadNewer',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      after: Schema.String,
    },
  },
  ({ accountId, chatId, after }) =>
    Effect.tryPromise(() => loadNewer(accountId, chatId, after)).pipe(
      Effect.match({
        onSuccess: messages =>
          Message.LoadedNewer({
            id: chatId,
            lines: messages.map(lineFrom).filter(showable),
            complete: messages.length === 0,
          }),
        onFailure: () =>
          Message.LoadedNewer({ id: chatId, lines: [], complete: false }),
      }),
    ),
)

/**
 * Where a tap on "Forwarded from" goes. A failure (the account is gone,
 * Telegram refused) reads as the original being unavailable.
 */
export const FollowForward = Command.make(
  'FollowForward',
  { args: { accountId: Schema.String, forward: ForwardInfo } },
  ({ accountId, forward }) =>
    Effect.tryPromise(() => forwardTarget(accountId, forward)).pipe(
      Effect.match({
        onSuccess: target => Message.FoundForwardTarget({ accountId, target }),
        onFailure: () =>
          Message.FoundForwardTarget({
            accountId,
            target: ForwardTarget.Notice({
              reason: t('The original message is not available'),
            }),
          }),
      }),
    ),
)

export const LoadMessageActions = Command.make(
  'LoadMessageActions',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() => messageActions(accountId, chatId, messageId)).pipe(
      Effect.match({
        onSuccess: actions =>
          Message.LoadedMessageActions({ chatId, messageId, actions }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

/** What may be done to every one of the messages chosen to delete. */
export const LoadDeletable = Command.make(
  'LoadDeletable',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageIds: Schema.Array(Schema.String),
    },
  },
  ({ accountId, chatId, messageIds }) =>
    Effect.forEach(
      messageIds,
      messageId =>
        Effect.tryPromise(() => messageActions(accountId, chatId, messageId)),
      { concurrency: 8 },
    ).pipe(
      Effect.map(all => ({
        canForAll: all.every(actions => actions.canDeleteForAll),
        canForSelf: all.every(actions => actions.canDeleteForSelf),
        goesWith: [...new Set(all.flatMap(actions => actions.goesWith ?? []))],
      })),
      Effect.option,
      Effect.map(allowed =>
        Message.LoadedDeletable({ chatId, messageIds, allowed }),
      ),
    ),
)

export const EditMessage = Command.make(
  'EditMessage',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
      text: Schema.String,
      // The message before, put back if the network refuses.
      before: Schema.Array(ChatLine),
    },
  },
  ({ accountId, chatId, messageId, text, before }) =>
    Effect.tryPromise(() =>
      editMessage(accountId, chatId, messageId, text),
    ).pipe(
      Effect.match({
        onSuccess: message =>
          Message.EditedMessage({ chatId, line: lineFrom(message) }),
        onFailure: error =>
          Message.FailedChange({
            chatId,
            before,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

export const DeleteChosen = Command.make(
  'DeleteChosen',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageIds: Schema.Array(Schema.String),
      revoke: Schema.Boolean,
      // The messages, put back if the network refuses.
      before: Schema.Array(ChatLine),
    },
  },
  ({ accountId, chatId, messageIds, revoke, before }) =>
    Effect.tryPromise(() =>
      deleteMessages(accountId, chatId, messageIds, revoke),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedChange({
            chatId,
            before,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

export const React = Command.make(
  'React',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
      emoji: Schema.String,
      add: Schema.Boolean,
      // The reactions before, put back if Telegram refuses.
      before: Schema.Array(Reaction),
    },
  },
  ({ accountId, chatId, messageId, emoji, add, before }) =>
    Effect.tryPromise(() =>
      react(accountId, chatId, messageId, emoji, add),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedReaction({
            chatId,
            messageId,
            reactions: before,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

export const Translate = Command.make(
  'Translate',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
      key: Schema.String,
    },
  },
  ({ accountId, chatId, messageId, key }) =>
    Effect.tryPromise(() =>
      // Into the language the browser is set to, as Telegram's apps do.
      translateMessage(
        accountId,
        chatId,
        messageId,
        navigator.language.split('-')[0] || 'en',
      ),
    ).pipe(
      Effect.match({
        onSuccess: text => Message.Translated({ key, text }),
        onFailure: () => Message.Translated({ key, text: 'failed' }),
      }),
    ),
)

/** Saves a file to the device's Downloads (the desktop and Android apps). */
export const SaveToDevice = Command.make(
  'SaveToDevice',
  {
    args: {
      accountId: Schema.String,
      fileId: Schema.Number,
      name: Schema.String,
      mime: Schema.String,
    },
  },
  ({ accountId, fileId, name, mime }) =>
    Effect.tryPromise(() => saveToDevice(accountId, fileId, name, mime)).pipe(
      Effect.match({
        onSuccess: where => Message.SavedToDevice({ where }),
        onFailure: failure,
      }),
    ),
)

export const CopyText = Command.make(
  'CopyText',
  { args: { text: Schema.String } },
  ({ text }) =>
    Effect.tryPromise(() => navigator.clipboard.writeText(text)).pipe(
      Effect.match({
        onSuccess: () => Message.SavedToDevice({ where: 'clipboard' }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

/** A chat-list change: pin, archive, mute, or mark read or unread. */
export const ChangeChat = Command.make(
  'ChangeChat',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      change: ChatChange,
      // The list the chat is in, for a pin.
      archived: Schema.Boolean,
    },
  },
  ({ accountId, chatId, change, archived }) =>
    Effect.tryPromise(() => {
      switch (change) {
        case 'Pin':
        case 'Unpin':
          return setPinned(accountId, chatId, change === 'Pin', archived)
        case 'Archive':
        case 'Unarchive':
          return setArchived(accountId, chatId, change === 'Archive')
        case 'UnarchivePinned':
          return setArchived(accountId, chatId, false).then(() =>
            setPinned(accountId, chatId, true, false),
          )
        case 'Mute':
        case 'Unmute':
          return setMuted(accountId, chatId, change === 'Mute')
        case 'Read':
        case 'Unread':
          return setChatRead(accountId, chatId, change === 'Read')
      }
    }).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedChangeChat({
            chatId,
            change,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

/**
 * A chat read as another own account is read as this one too (ones.ts). One
 * that cannot be reached is no fault of what the person does: nothing is said.
 */
export const ReadElsewhere = Command.make(
  'ReadElsewhere',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => setChatRead(accountId, chatId, true)).pipe(
      Effect.ignore,
      Effect.as(Message.CompletedQuietly()),
    ),
)

/**
 * Telegram's "Delete chat" for the open chat: deletes a private or secret
 * chat (for the other side too with `revoke`), or leaves a group or
 * channel. The chat leaves the list once Telegram has done it.
 */
export const DeleteChat = Command.make(
  'DeleteChat',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      revoke: Schema.Boolean,
    },
  },
  ({ accountId, chatId, revoke }) =>
    Effect.tryPromise(() => deleteChat(accountId, chatId, revoke)).pipe(
      Effect.match({
        onSuccess: () => Message.DeletedChat({ accountId, chatId }),
        onFailure: error =>
          Message.FailedDeleteChat({
            error: t('Could not delete the chat: {error}', {
              error: desktopFailure(error.cause),
            }),
          }),
      }),
    ),
)

/** The open chat's auto-delete timer; `before` comes back if refused. */
export const SetAutoDelete = Command.make(
  'SetAutoDelete',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      seconds: Schema.Number,
      before: Schema.Number,
    },
  },
  ({ accountId, chatId, seconds, before }) =>
    Effect.tryPromise(() => setAutoDelete(accountId, chatId, seconds)).pipe(
      Effect.match({
        onSuccess: () => Message.CompletedQuietly(),
        onFailure: error =>
          Message.FailedAutoDelete({
            chatId,
            seconds: before,
            error: t('Could not change auto-delete: {error}', {
              error: desktopFailure(error.cause),
            }),
          }),
      }),
    ),
)

/**
 * Logs an account out of Telegram (`logOut`), which also deletes its
 * local TDLib data.
 */
export const LogOut = Command.make(
  'LogOut',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(async () => {
      // Its pushes stop first: the logout ends the session they go to.
      await forgetPush(accountId).catch(() => undefined)
      await removeConnection(accountId)
      forgetSendsOf(accountId)
      forgetTextsOf(accountId)
    }).pipe(
      Effect.match({
        onSuccess: () => Message.LoggedOut({ accountId }),
        onFailure: error =>
          Message.FailedLogOut({
            error: t('Could not log out: {error}', {
              error: desktopFailure(error.cause),
            }),
          }),
      }),
    ),
)

/** Telegram's search for chats and messages matching the list's query. */
export const SearchTelegram = Command.make(
  'SearchTelegram',
  { args: { accountId: Schema.String, query: Schema.String } },
  ({ accountId, query }) =>
    Effect.tryPromise(async () => {
      // What one of the two finds shows without the other.
      const [chats, messages] = await Promise.allSettled([
        searchChats(accountId, query),
        searchMessages(accountId, query),
      ])
      return {
        chats: chats.status === 'fulfilled' ? chats.value : [],
        messages: messages.status === 'fulfilled' ? messages.value : [],
        failed: chats.status === 'rejected' || messages.status === 'rejected',
      }
    }).pipe(
      Effect.match({
        onSuccess: ({ chats, messages, failed }) =>
          Message.FoundChats({
            accountId,
            query,
            chats,
            messages: messages.filter(found => showable(found.line)),
            ...(failed ? { failed } : {}),
          }),
        onFailure: () =>
          Message.FoundChats({
            accountId,
            query,
            chats: [],
            messages: [],
            failed: true,
          }),
      }),
    ),
)

export const SearchInChat = Command.make(
  'SearchInChat',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      query: Schema.String,
      // "from:": only this member's messages.
      sender: Schema.optional(Schema.String),
    },
  },
  ({ accountId, chatId, query, sender }) =>
    Effect.tryPromise(() =>
      searchChatMessages(accountId, chatId, query, sender),
    ).pipe(
      Effect.match({
        onSuccess: messages =>
          Message.FoundInChat({
            chatId,
            query,
            lines: messages.map(lineFrom).filter(showable),
            ...(sender === undefined ? {} : { sender }),
          }),
        onFailure: () =>
          Message.FoundInChat({
            chatId,
            query,
            lines: [],
            failed: true,
            ...(sender === undefined ? {} : { sender }),
          }),
      }),
    ),
)

export const LoadStickers = Command.make(
  'LoadStickers',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() =>
      Promise.all([stickerPacks(accountId), recentStickers(accountId)]),
    ).pipe(
      Effect.match({
        onSuccess: ([packs, recent]) =>
          Message.LoadedStickers({ accountId, packs, recent }),
        onFailure: () => Message.FailedStickers(),
      }),
    ),
)

/**
 * Tells Telegram a voice or round video message was played
 * (`openMessageContent`): it shows as listened, to its sender too. Never in
 * ghost mode.
 */
export const OpenContent = Command.make(
  'OpenContent',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
    },
  },
  ({ accountId, chatId, messageId }) =>
    Effect.tryPromise(() => openContent(accountId, chatId, messageId)).pipe(
      Effect.match(quietly),
    ),
)

/** A page of a chat's shared media (`searchChatMessages` by kind). */
export const LoadSharedMedia = Command.make(
  'LoadSharedMedia',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      tab: SharedTab,
      from: Schema.optional(Schema.String),
      topic: Schema.optional(Schema.String),
    },
  },
  ({ accountId, chatId, tab, from, topic }) =>
    Effect.tryPromise(() =>
      // Saved Messages' Chats tab is its topics, not a search; Messages
      // lists what was saved from one of them.
      tab === 'chats' || tab === 'posts' || tab === 'members'
        ? Promise.resolve({ lines: [], next: undefined })
        : tab === 'messages'
          ? savedTopicMessages(accountId, topic ?? '', from)
          : sharedMedia(accountId, chatId, tab, from, topic),
    ).pipe(
      Effect.match({
        onSuccess: ({ lines, next }) =>
          Message.LoadedSharedMedia({
            chatId,
            tab,
            lines,
            more: from !== undefined,
            ...(topic === undefined ? {} : { topic }),
            ...(next === undefined ? {} : { next }),
          }),
        onFailure: () => Message.FailedSharedMedia({ chatId, tab }),
      }),
    ),
)

/** How many messages each shared media tab has (`getChatMessageCount`). */
export const LoadSharedCounts = Command.make(
  'LoadSharedCounts',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      topic: Schema.optional(Schema.String),
    },
  },
  ({ accountId, chatId, topic }) =>
    Effect.tryPromise(() => sharedCounts(accountId, chatId, topic)).pipe(
      Effect.match({
        onSuccess: counts =>
          Message.LoadedSharedCounts({
            chatId,
            counts,
            ...(topic === undefined ? {} : { topic }),
          }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

/** The chats Saved Messages has messages from. */
export const LoadSavedTopics = Command.make(
  'LoadSavedTopics',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => savedTopics(accountId)).pipe(
      Effect.match({
        onSuccess: topics => Message.LoadedSavedTopics({ topics }),
        onFailure: () => Message.LoadedSavedTopics({ topics: [] }),
      }),
    ),
)

/** Who or what a chat is, for its profile. */
export const LoadChatProfile = Command.make(
  'LoadChatProfile',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => chatProfile(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: info => Message.LoadedChatProfile({ chatId, info }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

/** Asks Telegram for custom emoji stickers (`getCustomEmojiStickers`). */
export const LoadCustomEmoji = Command.make(
  'LoadCustomEmoji',
  {
    args: { accountId: Schema.String, ids: Schema.Array(Schema.String) },
  },
  ({ accountId, ids }) =>
    Effect.tryPromise(() => customEmoji(accountId, ids)).pipe(
      Effect.match({
        onSuccess: emoji =>
          Message.LoadedCustomEmoji({ accountId, ids, emoji }),
        // Asked for and not found: the ordinary emoji keeps showing.
        onFailure: () =>
          Message.LoadedCustomEmoji({ accountId, ids, emoji: [] }),
      }),
    ),
)

/** Opens a message's link outside the page (`openLink`). */
export const OpenLink = Command.make(
  'OpenLink',
  { args: { url: Schema.String } },
  ({ url }) =>
    Effect.tryPromise(() => openLink(url)).pipe(Effect.match(quietly)),
)

export const LoadPack = Command.make(
  'LoadPack',
  { args: { accountId: Schema.String, setId: Schema.String } },
  ({ accountId, setId }) =>
    Effect.tryPromise(() => stickerPack(accountId, setId)).pipe(
      Effect.match({
        onSuccess: pack => Message.LoadedPack({ pack }),
        onFailure: error =>
          Message.FailedPack({ error: desktopFailure(error.cause) }),
      }),
    ),
)

export const InstallPack = Command.make(
  'InstallPack',
  {
    args: {
      accountId: Schema.String,
      setId: Schema.String,
      installed: Schema.Boolean,
    },
  },
  ({ accountId, setId, installed }) =>
    Effect.tryPromise(() =>
      setStickerPackInstalled(accountId, setId, installed),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.ChangedPack({ setId, installed }),
        onFailure: error =>
          Message.FailedPack({ error: desktopFailure(error.cause) }),
      }),
    ),
)

export const SendSticker = Command.make(
  'SendSticker',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      sticker: StickerItem,
      replyTo: Schema.optional(Schema.String),
      options: Schema.optional(SendOptions),
    },
  },
  ({ accountId, chatId, sticker, replyTo, options }) =>
    Effect.tryPromise(() =>
      sendAnySticker(
        accountId,
        chatId,
        { accountId, sticker },
        replyTo,
        options,
      ),
    ).pipe(
      Effect.match({
        onSuccess: message =>
          Message.SentMessage({
            id: chatId,
            line: lineFrom(message),
          }),
        onFailure: error =>
          Message.FailedSend({
            id: chatId,
            text: '',
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)

/**
 * Photos and videos picked together, sent as one album, as Telegram groups
 * them (outgoing.ts shows them meanwhile).
 */
export const SendAlbum = Command.make(
  'SendAlbum',
  {
    args: { ...albumArgs, sending: outgoingKey, alone: outgoingAlone },
  },
  ({
    accountId,
    chatId,
    files,
    caption,
    replyTo,
    options,
    covered,
    batch,
    sending,
    alone,
  }) =>
    Effect.tryPromise(async () => {
      if (sending !== undefined) {
        keepSend(
          sending,
          { accountId, chatId, caption, alone },
          files.map(file => ({ file, kind: kindForFile(file) })),
        )
      }
      const messages = await sendAlbum(
        accountId,
        chatId,
        files,
        caption,
        replyTo,
        { batch, covered, options },
      )
      forget(sending === undefined ? [] : [sending])
      cameAgain(sendKey(sending))
      return messages
    }).pipe(
      Effect.match({
        onSuccess: messages =>
          Message.SentAlbum({
            id: chatId,
            lines: messages.map(lineFrom),
            sending,
          }),
        onFailure: error => {
          if (files.some(file => kindForFile(file) === 'photo')) {
            notSent(accountId, error, sending)
          }
          return Message.FailedSend({
            id: chatId,
            text: caption,
            error: desktopFailure(error.cause),
            sending,
          })
        },
      }),
    ),
)

/** Kinds shown as a picture: what was picked shows while it uploads. */
export const isVisual = (kind: MediaKind): boolean =>
  kind === 'photo' ||
  kind === 'video' ||
  kind === 'animation' ||
  kind === 'sticker' ||
  kind === 'videoNote'

export const SetOnline = Command.make(
  'SetOnline',
  { args: { accountId: Schema.String, online: Schema.Boolean } },
  ({ accountId, online }) =>
    Effect.tryPromise(() => setOnline(accountId, online)).pipe(
      Effect.match(quietly),
    ),
)

/**
 * Tells an account's TDLib the device's network may have changed, so it
 * reopens its connections at once. A phone's connections die without a
 * word in the background or on another network, and TDLib waits over two
 * minutes for a dead one while the account is offline: a voice message
 * sent then waited that long.
 */
export const NetworkChanged = Command.make(
  'NetworkChanged',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => networkChanged(accountId)).pipe(
      Effect.match(quietly),
    ),
)

/** Connects an account now, as the person asked (`tryAgain`). */
export const TryAgain = Command.make(
  'TryAgain',
  { args: { accountId: Schema.String } },
  ({ accountId }) =>
    Effect.tryPromise(() => tryAgain(accountId)).pipe(Effect.match(quietly)),
)

/** Asks an account's network for the older chats it has not listed yet. */
export const MoreChats = Command.make(
  'MoreChats',
  { args: { accountId: Schema.String, all: Schema.Boolean } },
  ({ accountId, all }) =>
    Effect.tryPromise(() => moreChats(accountId, all)).pipe(
      Effect.match(quietly),
    ),
)

/**
 * Streamer mode where the shell can: the Android app hides itself from
 * screenshots and screen capture.
 */
export const SetSecure = Command.make(
  'SetSecure',
  { args: { secure: Schema.Boolean } },
  ({ secure }) =>
    Effect.sync(() => {
      const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
      if (typeof bridge === 'object' && bridge !== null) {
        const set: unknown = Reflect.get(bridge, 'setSecure')
        if (typeof set === 'function') {
          Reflect.apply(set, bridge, [secure])
        }
      }
      return Message.CompletedQuietly()
    }),
)

/**
 * Where the Android app has notifications come from: Google's FCM for the
 * networks that send it (`native`), else the UnifiedPush distributor
 * (docs/plans/android-native-push.md). Nothing elsewhere.
 */
export const SetPushMode = Command.make(
  'SetPushMode',
  { args: { native: Schema.Boolean } },
  ({ native }) =>
    Effect.sync(() => {
      const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
      if (typeof bridge === 'object' && bridge !== null) {
        const set: unknown = Reflect.get(bridge, 'setPushMode')
        if (typeof set === 'function') {
          Reflect.apply(set, bridge, [native])
        }
      }
      return Message.CompletedQuietly()
    }),
)

/**
 * Whether the Android app stays connected to a network while it is closed
 * (StayConnected.kt). Nothing elsewhere.
 */
export const SetStayConnected = Command.make(
  'SetStayConnected',
  { args: { network: StaysConnected, on: Schema.Boolean } },
  ({ network, on }) =>
    Effect.sync(() => {
      const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
      if (typeof bridge === 'object' && bridge !== null) {
        const set: unknown = Reflect.get(bridge, 'setStayConnected')
        if (typeof set === 'function') {
          Reflect.apply(set, bridge, [network, on])
        }
      }
      return Message.CompletedQuietly()
    }),
)

/** Opens what a notification names: a chat, or a reminder (`reminder:<id>`). */
const openNotified = (id: string | undefined) =>
  id === undefined || id === ''
    ? Message.CompletedQuietly()
    : id.startsWith('reminder:')
      ? Message.ClickedReminder({ id: id.slice('reminder:'.length) })
      : Message.ClickedChat({ id })

/**
 * The chat a tapped notification opens. The Android app keeps it until the
 * page takes it (`takeChat` in MainActivity.kt), so a notification that
 * started the app opens its chat once the accounts are back. The desktop
 * app keeps a clicked reminder's (desktop/src/later.rs).
 */
export const TakeNotifiedChat = Command.make('TakeNotifiedChat', {}, () =>
  Effect.promise(async () => {
    const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
    if (typeof bridge !== 'object' || bridge === null) {
      // The browser: a clicked Web Push notification (push.ts).
      return openNotified(
        inApp() ? await desktopNotified().catch(() => '') : takeNotifiedChat(),
      )
    }
    const take: unknown = Reflect.get(bridge, 'takeChat')
    const id: unknown =
      typeof take === 'function' ? Reflect.apply(take, bridge, []) : ''
    return openNotified(typeof id === 'string' ? id : '')
  }),
)

/**
 * Turns the browser's notifications on: asks for permission (the switch's
 * click is the gesture), then subscribes every account
 * (docs/plans/web-push.md).
 */
export const EnablePush = Command.make(
  'EnablePush',
  { args: { accountIds: Schema.Array(Schema.String) } },
  ({ accountIds }) =>
    Effect.tryPromise(() => enablePush(accountIds)).pipe(
      Effect.match({
        onSuccess: () => Message.EnabledNotifications(),
        onFailure: error =>
          Message.FailedNotifications({
            error:
              error.cause instanceof PushUnavailable
                ? error.cause.message
                : t('Could not turn notifications on: {error}', {
                    error: desktopFailure(error.cause),
                  }),
          }),
      }),
    ),
)

/**
 * Subscribes accounts without asking, while notifications are on: at start
 * and after a login. A network that refuses is tried again next start.
 */
export const RegisterPush = Command.make(
  'RegisterPush',
  { args: { accountIds: Schema.Array(Schema.String) } },
  ({ accountIds }) =>
    Effect.tryPromise(() => registerPush(accountIds)).pipe(
      Effect.match(quietly),
    ),
)

/** Turns the browser's notifications off for every account. */
export const DisablePush = Command.make(
  'DisablePush',
  { args: { accountIds: Schema.Array(Schema.String) } },
  ({ accountIds }) =>
    Effect.tryPromise(() => disablePush(accountIds)).pipe(
      Effect.match(quietly),
    ),
)

/** A chat opened in the page: its notification comes down. */
export const CloseChatNotifications = Command.make(
  'CloseChatNotifications',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => closeChatNotifications(accountId, chatId)).pipe(
      Effect.match(quietly),
    ),
)

/** Keeps the per-device settings in localStorage. */
export const StoreSettings = Command.make(
  'StoreSettings',
  { args: { json: Schema.String } },
  ({ json }) =>
    Effect.sync(() => {
      try {
        localStorage.setItem('crm-chat.settings', json)
      } catch {
        // The settings still apply to this tab when storage is blocked.
      }
      return Message.CompletedQuietly()
    }),
)

/** Where this device keeps the emoji used last. */
export const RECENT_EMOJI_KEY = 'crm-chat.recent-emoji'

/** Keeps the emoji used last in localStorage, for the panel's Recent. */
export const StoreRecentEmoji = Command.make(
  'StoreRecentEmoji',
  { args: { json: Schema.String } },
  ({ json }) =>
    Effect.sync(() => {
      try {
        localStorage.setItem(RECENT_EMOJI_KEY, json)
      } catch {
        // Still shown in this tab when storage is blocked.
      }
      return Message.CompletedQuietly()
    }),
)

/** The chat's pinned message, for its bar. */
export const LoadPinned = Command.make(
  'LoadPinned',
  { args: { accountId: Schema.String, chatId: Schema.String } },
  ({ accountId, chatId }) =>
    Effect.tryPromise(() => pinnedMessage(accountId, chatId)).pipe(
      Effect.match({
        onSuccess: message =>
          Message.LoadedPinned({
            chatId,
            ...(message === undefined ? {} : { line: lineFrom(message) }),
          }),
        onFailure: () => Message.CompletedQuietly(),
      }),
    ),
)

/** Pins a message in its chat for everyone, or unpins it. */
export const SetMessagePinned = Command.make(
  'SetMessagePinned',
  {
    args: {
      accountId: Schema.String,
      chatId: Schema.String,
      messageId: Schema.String,
      pinned: Schema.Boolean,
    },
  },
  ({ accountId, chatId, messageId, pinned }) =>
    Effect.tryPromise(() =>
      setMessagePinned(accountId, chatId, messageId, pinned),
    ).pipe(
      Effect.match({
        onSuccess: () => Message.ChangedPin({ chatId }),
        onFailure: error =>
          Message.FailedPinMessage({
            chatId,
            messageId,
            pinned,
            error: desktopFailure(error.cause),
          }),
      }),
    ),
)
