/**
 * What each keyboard shortcut (`shortcuts.ts`) does. Most do what a button
 * does, so a press becomes that button's message; one whose button is not
 * there now does nothing, and its keys keep their usual meaning.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import { type Html, HtmlCommand, HtmlSubscription } from 'effect/ui/html'

import { closedChat } from './carriage'
import type { ChatLine } from './chatFace'
import { faceFor } from './chatFace'
import { canDeleteChat } from './deleteChat'
import { formats as canFormat } from './formatting'
import type { FormatKind } from './formattingSchema'
import {
  type Model,
  backMessage,
  isServerId,
  showLogin,
  storeSettings,
} from './main'
import { Message } from './message'
import { canHere, networkOfChat } from './networks'
import { ChatSearchField } from './overlays'
import { isUnread } from './readHere'
import {
  ListSearchField,
  activeFolder,
  folderTabs,
  openChat,
  shownChats,
} from './shellView'
import {
  type ShortcutId,
  changeShortcut,
  isShortcut,
  keysNow,
  keysOf,
  refusal,
  shortcutsFor,
  withKeys,
} from './shortcuts'
import { listedFace } from './shownChat'
import { invoke, messageActions } from './telegram'

type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>
type Press = HtmlSubscription.GlobalPayload<Html.KeyPayload>

/** Whether the desktop app runs the page: it has a window to quit. */
export const isDesktop = (model: Pick<Model, 'later'>): boolean =>
  Option.isSome(model.later.desktop)

// Commands

/** Whether the network lets the person's last message be edited. */
export const CheckEditLast = Command.make(
  'CheckEditLast',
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
        onSuccess: ({ canEdit }) =>
          Message.CheckedEditLast({ chatId, messageId, canEdit }),
        onFailure: () =>
          Message.CheckedEditLast({ chatId, messageId, canEdit: false }),
      }),
    ),
)

/** The desktop app's window: made small, closed as its button does, or quit. */
export const ChangeWindow = Command.make(
  'ChangeWindow',
  { args: { what: Schema.Literals(['minimise', 'hide', 'quit']) } },
  ({ what }) =>
    Effect.tryPromise(() => invoke('desktop_window', { what })).pipe(
      Effect.ignore,
      Effect.as(Message.CompletedQuietly()),
    ),
)

// The open chat

type SentLine = ChatLine & { readonly id: string }

const openLines = (model: Model): ReadonlyArray<SentLine> =>
  Option.match(model.maybeOpenChatId, {
    onNone: () => [],
    onSome: id =>
      faceFor(model.faces, id).lines.filter(
        (line): line is SentLine =>
          line.id !== undefined &&
          line.deleted !== true &&
          isServerId(line.id, networkOfChat(model, id)),
      ),
  })

/** The person's last message. None while it is still being sent: Up would
 *  edit the one before it. */
const lastOwn = (model: Model): SentLine | undefined => {
  const chatId = Option.getOrUndefined(model.maybeOpenChatId)
  const newest =
    chatId === undefined
      ? undefined
      : [...faceFor(model.faces, chatId).lines]
          .reverse()
          .find(
            line =>
              line.mine &&
              line.deleted !== true &&
              line.failed === undefined &&
              line.service === undefined,
          )
  const last = openLines(model).find(line => line === newest)
  return last === undefined ||
    last.poll !== undefined ||
    last.location !== undefined ||
    last.contacts !== undefined ||
    last.media?.kind === 'sticker'
    ? undefined
    : last
}

/** Whether something can be written in the open chat. */
const writes = (model: Model): boolean =>
  Option.exists(
    model.maybeOpenChatId,
    id =>
      closedChat(model, id) === undefined &&
      model.accounts
        .flatMap(account => account.chats)
        .find(chat => chat.id === id)?.kind !== 'Channel',
  )

// What each shortcut sends

const stepped = <A>(
  items: ReadonlyArray<A>,
  at: number,
  step: number,
): A | undefined =>
  at < 0 ? (step > 0 ? items[0] : items.at(-1)) : items[at + step]

const chatStep = (
  model: Model,
  step: -1 | 1,
  unread: boolean,
): Message | undefined => {
  const chats = shownChats(model)
  const open = Option.getOrUndefined(model.maybeOpenChatId)
  const at = chats.findIndex(({ id }) => id === open)
  const counts = (id: string) => isUnread(listedFace(model, id))
  const next = unread
    ? stepped(
        (step > 0
          ? chats.slice(at + 1)
          : chats.slice(0, Math.max(at, 0))
        ).filter(({ id }) => counts(id)),
        -1,
        step,
      )
    : stepped(chats, at, step)
  return next === undefined ? undefined : Message.PressedChat({ id: next.id })
}

const folderAt = (model: Model, index: number): Message | undefined => {
  const tab = model.archiveOpen ? undefined : folderTabs(model)[index]
  return tab === undefined
    ? undefined
    : Message.ClickedFolder({ folder: tab.key })
}

const folderStep = (model: Model, step: -1 | 1): Message | undefined => {
  const tabs = folderTabs(model)
  const at = tabs.findIndex(({ key }) => key === activeFolder(model))
  return folderAt(model, Math.max(at, 0) + step)
}

type Sends = (model: Model) => Message | undefined

const inChat =
  (message: (chatId: string) => Message | undefined): Sends =>
  model =>
    Option.match(model.maybeOpenChatId, {
      onNone: () => undefined,
      onSome: message,
    })

const always =
  (message: () => Message): Sends =>
  () =>
    message()

const where =
  (when: (model: Model) => boolean, message: () => Message): Sends =>
  model =>
    when(model) ? message() : undefined

const plays = (model: Model) =>
  Option.isSome(model.audio) || Option.isSome(model.roundVideo)

// Only in the message field, on what is chosen there.
const formats = (kind: FormatKind): Sends =>
  where(
    model => writes(model) && canFormat(model, kind),
    () => Message.ClickedFormat({ kind }),
  )

const SENDS: Readonly<Record<ShortcutId, Sends>> = {
  search: always(Message.PressedSearchChats),
  searchChat: model =>
    Option.isSome(model.maybeOpenChatId)
      ? Message.PressedSearchChat()
      : Message.PressedSearchChats(),
  nextChat: model => chatStep(model, 1, false),
  previousChat: model => chatStep(model, -1, false),
  nextUnread: model => chatStep(model, 1, true),
  previousUnread: model => chatStep(model, -1, true),
  closeChat: inChat(() => Message.ClickedBack()),
  savedMessages: always(Message.ClickedSavedMessages),
  archive: always(Message.ClickedArchive),
  contacts: always(Message.ClickedContacts),
  newChat: always(Message.ClickedNewChat),
  newGroup: always(Message.ClickedNewGroup),
  folder1: model => folderAt(model, 0),
  folder2: model => folderAt(model, 1),
  folder3: model => folderAt(model, 2),
  folder4: model => folderAt(model, 3),
  folder5: model => folderAt(model, 4),
  folder6: model => folderAt(model, 5),
  folder7: model => folderAt(model, 6),
  folder8: model => folderAt(model, 7),
  nextFolder: model => folderStep(model, 1),
  previousFolder: model => folderStep(model, -1),
  markRead: inChat(chatId => Message.ClickedMarkRead({ chatId, read: true })),
  mute: model =>
    canHere(model, 'mute')
      ? inChat(() => Message.ClickedMute())(model)
      : undefined,
  pin: model =>
    canHere(model, 'pinChats')
      ? inChat(chatId =>
          Message.ClickedPinChat({
            chatId,
            pinned: faceFor(model.faces, chatId).pinned !== true,
          }),
        )(model)
      : undefined,
  archiveChat: model =>
    canHere(model, 'archive')
      ? inChat(chatId =>
          Message.ClickedArchiveChat({
            chatId,
            archived: faceFor(model.faces, chatId).archived !== true,
          }),
        )(model)
      : undefined,
  deleteChat: where(
    model => Option.exists(openChat(model), chat => canDeleteChat(model, chat)),
    Message.ClickedDeleteChat,
  ),
  profile: inChat(chatId => Message.ClickedChatInfo({ chatId })),
  chatMenu: inChat(() => Message.ClickedHeaderMenu()),
  scheduled: model =>
    canHere(model, 'scheduled')
      ? inChat(() => Message.ClickedScheduledMessages())(model)
      : undefined,
  // Up in a written text moves the caret, and in a list the focus.
  editLast: where(
    model =>
      model.draft === '' &&
      model.query === '' &&
      model.headerTool === 'Closed' &&
      Option.isNone(model.editing) &&
      writes(model) &&
      lastOwn(model) !== undefined,
    Message.PressedEditLast,
  ),
  replyPrevious: where(writes, () => Message.PressedReplyStep({ step: -1 })),
  replyNext: where(writes, () => Message.PressedReplyStep({ step: 1 })),
  attach: where(writes, Message.ClickedAttach),
  emoji: where(writes, Message.ClickedEmoji),
  recordVoice: where(
    model => writes(model) && canHere(model, 'voice') && model.draft === '',
    Message.ClickedRecordVoice,
  ),
  bold: formats('bold'),
  italic: formats('italic'),
  underline: formats('underline'),
  strike: formats('strike'),
  code: formats('code'),
  spoiler: formats('spoiler'),
  quote: formats('quote'),
  link: formats('link'),
  playPause: where(plays, Message.ClickedPlayerToggle),
  nextTrack: where(plays, () => Message.ClickedPlayerStep({ step: 1 })),
  previousTrack: where(plays, () => Message.ClickedPlayerStep({ step: -1 })),
  stopPlayer: where(plays, Message.ClickedPlayerClose),
  viewerPrevious: model => viewerStep(model, -1),
  viewerNext: model => viewerStep(model, 1),
  close: model =>
    Option.isSome(model.viewer)
      ? Message.ClosedViewer()
      : Option.isSome(model.stories.viewer)
        ? Message.ClosedStories()
        : // What Back closes, but never the open chat itself.
          Option.getOrUndefined(
            Option.filter(
              backMessage(model),
              message => message._tag !== 'ClickedBack',
            ),
          ),
  settings: always(Message.ClickedSettings),
  shortcuts: always(() => Message.ClickedSettingsTab({ tab: 'Shortcuts' })),
  music: always(Message.ClickedLibrary),
  theme: always(Message.ClickedTheme),
  ghost: always(Message.ToggledGhost),
  minimise: where(isDesktop, () => Message.PressedWindow({ what: 'minimise' })),
  hide: where(isDesktop, () => Message.PressedWindow({ what: 'hide' })),
  quit: where(isDesktop, () => Message.PressedWindow({ what: 'quit' })),
}

const viewerStep = (model: Model, step: -1 | 1): Message | undefined =>
  Option.isSome(model.viewer)
    ? Message.SteppedViewer({ step })
    : Option.isSome(model.stories.viewer)
      ? Message.SteppedStory({ step })
      : undefined

// Work over anything: closing it, the player, and the app's window.
const ANYWHERE = new Set<ShortcutId>([
  'close',
  'playPause',
  'nextTrack',
  'previousTrack',
  'stopPlayer',
  'theme',
  'minimise',
  'hide',
  'quit',
])

// What Back closes while the chats and the composer still have the keyboard.
const UNDER_KEYS = new Set<Message['_tag']>([
  'ClickedBack',
  'ClickedCancelReply',
  'ClickedCancelEdit',
  'ClickedHeaderSearch',
  'ClickedSearchByMember',
  'ClickedHeaderMenu',
  'ClickedEmoji',
  'ClosedLinkField',
  'UpdatedQuery',
  'ClickedArchive',
])

/** Whether a dialog, a menu or a recording has the keyboard. */
const covered = (model: Model): boolean =>
  Option.exists(backMessage(model), message => !UNDER_KEYS.has(message._tag))

const usable = (model: Model, id: ShortcutId): boolean => {
  if (model.starting || showLogin(model)) {
    return id === 'close' || id === 'quit' || id === 'minimise'
  }
  if (ANYWHERE.has(id)) {
    return true
  }
  const viewing =
    Option.isSome(model.viewer) || Option.isSome(model.stories.viewer)
  return id === 'viewerNext' || id === 'viewerPrevious'
    ? viewing
    : !viewing && !covered(model)
}

/** What a press in the settings gives the shortcut that waits for keys. */
const captured = (press: Press): Message | undefined => {
  const keys = keysOf(press)
  return keys === '' ? undefined : Message.PressedShortcutKeys({ keys })
}

/** What a press on the page does; undefined leaves it to the page. */
export const pressed = (model: Model, press: Press): Message | undefined => {
  if (press.composing || press.modal) {
    return undefined
  }
  // Before the dialog's own keys: Esc and Tab may be what is chosen.
  if (Option.isSome(model.shortcutCapture)) {
    return captured(press)
  }
  if (press.defaultPrevented) {
    return undefined
  }
  for (const { id, held } of shortcutsFor(model.settings.shortcuts, press)) {
    const message =
      (press.repeat && held !== true) ||
      !usable(model, id) ||
      // A plain arrow in a field moves its caret, but for the one that
      // edits, which is for the empty message field only.
      (id === 'editLast' && !press.editable) ||
      ((id === 'viewerNext' || id === 'viewerPrevious') && press.editable)
        ? undefined
        : SENDS[id](model)
    if (message !== undefined) {
      return message
    }
  }
  return undefined
}

/** The page's one listener for keys: two for the same event end the page. */
export const shortcutSubscription = (model: Model) =>
  HtmlSubscription.onDocument('keydown', press => pressed(model, press), {
    preventDefault: true,
  })

// Updates

const changed = (
  $: Step,
  action: string,
  change: Parameters<typeof changeShortcut>[2],
): Step =>
  isShortcut(action)
    ? storeSettings($, {
        ...$.model.settings,
        shortcuts: changeShortcut($.model.settings.shortcuts, action, change),
      })
    : $

const uncaptured = ($: Step): Step =>
  $.evolve({ shortcutCapture: Option.none() })

const focusing = ($: Step, field: typeof ListSearchField): Step =>
  $.run(HtmlCommand.focus(field, () => Message.CompletedQuietly()))

/** The handlers of the messages in `shortcuts.ts`. */
export const shortcutUpdates = {
  ClickedShortcutKeys: (
    $: Step,
    { action, instead }: Of<'ClickedShortcutKeys'>,
  ): Step =>
    $.evolve({
      shortcutCapture: Option.some({ action, instead, note: '' }),
    }),
  CancelledShortcutKeys: uncaptured,
  PressedShortcutKeys: ($: Step, { keys }: Of<'PressedShortcutKeys'>): Step =>
    Option.match($.model.shortcutCapture, {
      onNone: () => $,
      onSome: capture => {
        // Esc leaves the keys as they are, but for the one it is for.
        if (keys === 'Escape' && capture.action !== 'close') {
          return uncaptured($)
        }
        const note = refusal(keys)
        return note === '' && isShortcut(capture.action)
          ? changed(uncaptured($), capture.action, {
              keys: withKeys(
                keysNow($.model.settings.shortcuts, capture.action),
                capture.instead,
                keys,
              ),
            })
          : $.evolve({ shortcutCapture: Option.some({ ...capture, note }) })
      },
    }),
  ClickedClearShortcut: (
    $: Step,
    { action }: Of<'ClickedClearShortcut'>,
  ): Step => changed(uncaptured($), action, { keys: [] }),
  ToggledShortcut: ($: Step, { action }: Of<'ToggledShortcut'>): Step =>
    changed(uncaptured($), action, {
      off: $.model.settings.shortcuts?.[action]?.off !== true,
    }),
  ClickedUsualShortcut: (
    $: Step,
    { action }: Of<'ClickedUsualShortcut'>,
  ): Step => {
    const { [action]: _, ...shortcuts } = $.model.settings.shortcuts ?? {}
    return storeSettings(uncaptured($), { ...$.model.settings, shortcuts })
  },
  ClickedUsualShortcuts: ($: Step): Step =>
    storeSettings(uncaptured($), { ...$.model.settings, shortcuts: {} }),
  PressedSearchChats: ($: Step): Step =>
    focusing($.evolve({ archiveOpen: false }), ListSearchField),
  // Open already: only the focus goes back to it.
  PressedSearchChat: ($: Step): Step =>
    focusing(
      $.model.headerTool === 'Search'
        ? $
        : $.evolve({
            headerTool: 'Search',
            headerMenuOpen: false,
            autoDeleteOpen: false,
          }),
      ChatSearchField,
    ),
  PressedEditLast: ($: Step): Step => {
    const chatId = Option.getOrUndefined($.model.maybeOpenChatId)
    const line = lastOwn($.model)
    return chatId === undefined || line === undefined
      ? $
      : $.run(
          CheckEditLast.make({
            accountId: $.model.selectedAccountId,
            chatId,
            messageId: line.id,
          }),
        )
  },
  // Up again goes to the one before, down past the last answers none.
  PressedReplyStep: ($: Step, { step }: Of<'PressedReplyStep'>): Step => {
    const chatId = Option.getOrUndefined($.model.maybeOpenChatId)
    const lines = openLines($.model)
    const reply = Option.getOrUndefined($.model.reply)
    if (chatId === undefined || (reply === undefined && step > 0)) {
      return $
    }
    const at =
      reply?.chatId === chatId
        ? lines.findIndex(line => line.id === reply.messageId)
        : -1
    const next = at < 0 ? lines.at(-1) : lines[at + step]
    return next === undefined
      ? step > 0
        ? $.evolve({ reply: Option.none() })
        : $
      : $.evolve({
          reply: Option.some({ chatId, messageId: next.id }),
          composerFocus: asked => asked + 1,
        })
  },
  PressedWindow: ($: Step, { what }: Of<'PressedWindow'>): Step =>
    $.run(ChangeWindow.make({ what })),
}
