// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlCommand } from 'effect/ui/html'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { VirtualList } from 'effect/ui/kit'
import { Locator, Story } from 'effect/ui/testing'
import { expect, test, vi } from 'vitest'

import { PlayAudio } from './audioPlayer'
import { LoadBots } from './botCalls'
import { type ChatLine, LiveEvent, type StoredFace } from './chatFace'
import {
  CancelFirstMessage,
  ChangeChat,
  DeleteChat,
  DeleteChosen,
  EditMessage,
  FirstMessage,
  FollowForward,
  LoadAround,
  LoadChatProfile,
  LoadCustomEmoji,
  LoadDeletable,
  LoadMessageActions,
  LoadNewer,
  LoadPinned,
  LoadSavedTopics,
  LoadSharedCounts,
  LoadSharedMedia,
  LoadStart,
  LoadStickers,
  LogOut,
  MoreChats,
  NetworkChanged,
  OpenContent,
  OpenLink,
  React,
  SaveToDevice,
  SearchTelegram,
  SendAlbum,
  SendSticker,
  SetAutoDelete,
  SetMessagePinned,
  StoreRecentEmoji,
  StoreSettings,
} from './commands'
import { FindReactionEffect } from './effects'
import { EmojiField } from './emojiField'
import { ForwardAcross, WatchForward } from './forward'
import { SwipeGestures } from './gestures'
import { LoadMembership } from './join'
import {
  App,
  BACK_EVENT,
  BeginLogin,
  ListSavedMessages,
  LoadFile,
  LoadHistory,
  LoadPresence,
  MarkRead,
  Message,
  type Model,
  SendMedia,
  SendMessage,
  backMessage,
  backgroundDownloads,
  initialModel,
  lineIn,
  toggleReaction,
} from './main'
import { NowPlaying } from './nowPlaying'
import { LookAtOutgoing } from './outgoing'
import { LoadPersonOfChat } from './people'
import { LoadPins } from './pins'
import { adjacentTrack } from './player'
import { RecordButton } from './recordButton'
import { PlayRoundVideo } from './roundVideo'
import { LoadShelf } from './stickerShelf'
import { ForwardTarget } from './telegram'
import { albumLayout, heldRows, rowsOf } from './threadView'
import { WatchThread } from './threadWatch'
import { topicThreadId } from './topics'
import { RecordVideo } from './videoRecorder'
import { LoadVideoSizes, StreamFile } from './videoSizes'
import { ViewerVideo } from './viewerVideo'
import { ZoomPhoto } from './viewerZoom'
import { LeavePlace, ReturnToPlace } from './whoPlace'

const quiet = Message.CompletedQuietly()

// Saved Messages, as the client gives it.
const savedChat = {
  accountId: 'a',
  chat: { id: 'a:9', title: 'Saved Messages', kind: 'Saved' as const },
}

const line = (
  id: string,
  text: string,
  extra: Partial<ChatLine> = {},
): ChatLine => ({
  id,
  text,
  mine: false,
  time: '12:00',
  date: 1_700_000_000,
  ...extra,
})

const face = (id: string, extra: Partial<StoredFace> = {}): StoredFace => ({
  id,
  time: '12:00',
  preview: 'hi',
  unread: 0,
  receipt: 'none',
  lines: [],
  ...extra,
})

const account = {
  id: 'a',
  title: 'Me',
  network: 'telegram',
  chats: [
    { id: 'a:1', title: 'Ann', kind: 'Dialog' },
    { id: 'a:2', title: 'Team', kind: 'Group' },
    { id: 'a:3', title: 'Old friend', kind: 'Dialog' },
  ],
} satisfies typeof import('./telegram').Account.Type

const signedIn: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [account],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
  faces: [
    face('a:1', { order: '10', date: 3 }),
    face('a:2', { order: '20', date: 2 }),
    face('a:3', { order: '5', archived: true, date: 1 }),
  ],
})

/** The open chat Ann with two messages, the first one Telegram has. */
const openAnn: Model = UiStruct.evolve(signedIn, {
  maybeOpenChatId: Option.some('a:1'),
  faces: [
    face('a:1', {
      order: '10',
      history: 'Loaded',
      lines: [
        line('1048576', 'Hello there'),
        line('2097152', 'Second', { mine: true }),
      ],
    }),
    face('a:2', { order: '20' }),
    face('a:3', { order: '5', archived: true }),
  ],
})

const pendingArgs = (
  s: {
    readonly pending: ReadonlyArray<{
      readonly command: { readonly name: string; readonly args: unknown }
    }>
  },
  name: string,
) =>
  s.pending
    .filter(item => item.command.name === name)
    .map(item => Object(item.command.args))

test('albums are one row, laid out as Telegram does', () => {
  const album = (id: string) =>
    line(id, '', {
      album: 'x',
      media: {
        kind: 'photo',
        fileId: Number(id),
        width: 800,
        height: 600,
        duration: 0,
        name: '',
        mime: 'image/jpeg',
        size: 1,
        caption: '',
        secret: false,
        spoiler: false,
      },
    })
  const rows = rowsOf([
    line('1', 'before'),
    album('2'),
    album('3'),
    album('4'),
    line('5', 'after'),
  ])
  expect(rows.map(row => row.lines.length)).toEqual([1, 3, 1])
  expect(albumLayout(2)).toEqual([2])
  expect(albumLayout(3)).toEqual([1, 2])
  expect(albumLayout(4)).toEqual([2, 2])
  expect(albumLayout(7)).toEqual([3, 2, 2])
  expect(albumLayout(10).reduce((sum, count) => sum + count, 0)).toBe(10)
})

test('a reaction replaces the last one, as for accounts without Premium', () => {
  const before = [
    { emoji: '👍', count: 2, chosen: true },
    { emoji: '❤', count: 1, chosen: false },
  ]
  expect(toggleReaction(before, '❤', true)).toEqual([
    { emoji: '👍', count: 1, chosen: false },
    { emoji: '❤', count: 2, chosen: true },
  ])
  expect(toggleReaction(before, '👍', false)).toEqual([
    { emoji: '👍', count: 1, chosen: false },
    { emoji: '❤', count: 1, chosen: false },
  ])
})

// A rebuilt message field loses the focus, and a phone closes its keyboard;
// a scene fails on any mount it was not told to expect, so a second
// EmojiField mount here means the field was rebuilt.
test('the message field keeps its node while bars come and go', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(openAnn, {
        faces: [
          face('a:1', {
            order: '10',
            history: 'Loaded',
            oldestId: '1048576',
            older: 'Idle',
            lines: [
              line('1048576', 'Hello there'),
              line('2097152', 'Second', { mine: true }),
            ],
          }),
        ],
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
    // The reply bar comes with a swipe, and goes with the send.
    s.mounted(SwipeGestures({ back: true, reply: true }), {
      kind: 'reply',
      messageId: '1048576',
    })
    s.mounted(EmojiField({ text: '', focus: 1 }), {
      kind: 'input',
      text: 'sure',
    })
    s.click(HtmlLocator.role('button', { name: 'Send' }))
      // Sent, the field is empty: the record button is back.
      .expectMount(RecordButton({}))
      .resolve(
        SendMessage,
        Message.SentMessage({
          id: 'a:1',
          line: line('3145728', 'sure', { mine: true }),
        }),
      )
      // In-chat search and the older-page pill come and go above it.
      .click(HtmlLocator.role('button', { name: 'Search' }))
      .resolve(HtmlCommand.Focus, { found: true })
      .click(HtmlLocator.role('button', { name: 'Search' }))
      .childEmit(VirtualList, 'thread:a:1', {
        _tag: 'Scrolled',
        first: 0,
        last: 1,
        atStart: true,
        atEnd: false,
        offset: 0,
        height: 600,
        length: 2,
        scrolling: true,
      })
      .resolve(LoadHistory, Message.LoadedHistory({ id: 'a:1', lines: [] }))
  }).pipe(Effect.scoped, Effect.runSync)
})

// The list keeps the top of the row the screen's top cuts in place, so a row
// that got shorter there, its day or name gone, took all below it up.
test('the first loaded message waits for the page before it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const page = (from: number, count: number) =>
      Array.from({ length: count }, (_, index) =>
        line(String(from + index), 'hi'),
      )
    s.given(
      UiStruct.evolve(openAnn, {
        faces: [
          face('a:1', {
            history: 'Loaded',
            oldestId: '100',
            older: 'Idle',
            lines: page(100, 30),
          }),
        ],
      }),
    )
    const held = () => {
      const open = s.model.faces.find(item => item.id === 'a:1')
      return open === undefined ? -1 : heldRows(open, rowsOf(open.lines), [])
    }
    const answered = (
      message: Parameters<typeof s.resolve<typeof LoadHistory>>[1],
    ) =>
      s
        .send(Message.ScrolledThread({ id: 'a:1', first: 0, atEnd: false }))
        .resolve(LoadHistory, message)
    expect(held()).toBe(1)
    // The page did not come: what is loaded is all there is to show.
    answered(Message.FailedOlderHistory({ id: 'a:1' }))
    expect(held()).toBe(0)
    // It came: the first of its own waits in turn.
    answered(
      Message.LoadedHistory({
        id: 'a:1',
        older: true,
        before: '100',
        oldestId: '90',
        lines: page(90, 10),
      }),
    )
    expect(held()).toBe(1)
    // Nothing is before it.
    answered(
      Message.LoadedHistory({
        id: 'a:1',
        older: true,
        before: '90',
        lines: [],
        complete: true,
      }),
    )
    expect(held()).toBe(0)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('few messages, and one looked for, are drawn at once', () => {
  const rows = (count: number) =>
    rowsOf(
      Array.from({ length: count }, (_, index) => line(String(index), 'hi')),
    )
  const paging = { ...face('a:1'), oldestId: '0', older: 'Idle' as const }
  const many = rows(30)
  expect(heldRows(paging, many, [undefined])).toBe(1)
  expect(heldRows(paging, many, [many[0]])).toBe(0)
  expect(heldRows(paging, rows(20), [])).toBe(0)
  expect(heldRows({ ...paging, older: 'Complete' }, many, [])).toBe(0)
  expect(heldRows(face('a:1'), many, [])).toBe(0)
})

test('scrolled up, buttons go to the first message and back to the newest', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(openAnn)
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      // At the newest message nothing floats over the thread.
      .expect(HtmlLocator.role('button', { name: 'Go to first message' }))
      .toBeAbsent()
      .childEmit(VirtualList, 'thread:a:1', {
        _tag: 'Scrolled',
        first: 40,
        last: 50,
        atStart: false,
        atEnd: false,
        offset: 0,
        height: 600,
        length: 2,
        scrolling: true,
      })
      .expect(HtmlLocator.role('button', { name: 'Scroll to newest messages' }))
      .toExist()
      .click(HtmlLocator.role('button', { name: 'Go to first message' }))
    expect(pendingArgs(s, 'FirstMessage')).toEqual([
      { accountId: 'a', chatId: 'a:1' },
    ])
    s.resolve(
      FirstMessage,
      Message.FailedFirstMessage({ chatId: 'a:1', error: 'offline' }),
    )
      .click(HtmlLocator.role('button', { name: 'Scroll to newest messages' }))
      .expect(HtmlLocator.role('button', { name: 'Go to first message' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test.each([
  [false, 'and any other'],
  [true, 'and no others'],
])('the menu offers the listed reactions (only these: %s) %s', only => {
  Effect.gen(function* () {
    const arrow = HtmlLocator.role('button', { name: 'More reactions' })
    const actions = {
      canEdit: false,
      canDeleteForAll: false,
      canDeleteForSelf: true,
      canReply: true,
      canTranslate: false,
      canPin: false,
      reactions: ['👍', '❤️'],
    }
    const menu = Option.some({
      chatId: 'a:1',
      messageId: '1048576',
      x: 10,
      y: 10,
      actions: Option.some(
        only ? { ...actions, onlyListedReactions: true } : actions,
      ),
    })
    const model = UiStruct.evolve(openAnn, {
      accounts: [{ ...account, network: 'whatsapp' as const }],
      reportedFeatures: [
        { network: 'whatsapp' as const, features: ['anyReaction' as const] },
      ],
    })
    const s = yield* HtmlScene.make(App, {})
    s.given(UiStruct.evolve(model, { messageMenu: menu }))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expect(HtmlLocator.role('button', { name: 'React 👍' }))
      .toExist()
    if (only) {
      s.expect(arrow).toBeAbsent()
    } else {
      s.expect(arrow).toExist()
    }
  }).pipe(Effect.scoped, Effect.runSync)
})

test('replying sends the reply target, and the reply bar clears', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn)
      .send(
        Message.OpenedMessageMenu({
          chatId: 'a:1',
          messageId: '1048576',
          x: 10,
          y: 10,
        }),
      )
      .resolve(LoadMessageActions, quiet)
      .send(Message.ClickedReply({ chatId: 'a:1', messageId: '1048576' }))
    expect(Option.isNone(s.model.messageMenu)).toBe(true)
    expect(s.model.reply).toEqual(
      Option.some({ chatId: 'a:1', messageId: '1048576' }),
    )
    s.send(Message.UpdatedDraft({ value: 'sure' })).send(Message.ClickedSend())
    expect(pendingArgs(s, 'SendMessage')).toEqual([
      {
        accountId: 'a',
        chatId: 'a:1',
        text: 'sure',
        fixture: false,
        replyTo: '1048576',
      },
    ])
    expect(Option.isNone(s.model.reply)).toBe(true)
    s.resolve(
      SendMessage,
      Message.SentMessage({
        id: 'a:1',
        line: line('3145728', 'sure', { mine: true }),
      }),
    )
    // A swipe on a message replies too.
    s.send(Message.SwipedReply({ messageId: '2097152' }))
    expect(s.model.reply).toEqual(
      Option.some({ chatId: 'a:1', messageId: '2097152' }),
    )
    expect(Option.getOrUndefined(backMessage(s.model))).toEqual(
      Message.ClickedCancelReply(),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('editing puts the text in the composer and saves it with Send', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn).send(
      Message.ClickedEdit({ chatId: 'a:1', messageId: '2097152' }),
    )
    expect(s.model.draft).toBe('Second')
    s.send(Message.UpdatedDraft({ value: 'Second, fixed' })).send(
      Message.ClickedSend(),
    )
    expect(pendingArgs(s, 'EditMessage')).toMatchObject([
      {
        accountId: 'a',
        chatId: 'a:1',
        messageId: '2097152',
        text: 'Second, fixed',
      },
    ])
    const edited = s.model.faces.find(item => item.id === 'a:1')?.lines[1]
    expect(edited?.text).toBe('Second, fixed')
    expect(edited?.edited).toBe(true)
    s.resolve(
      EditMessage,
      Message.EditedMessage({
        chatId: 'a:1',
        line: line('2097152', 'Second, fixed', { mine: true, edited: true }),
      }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

/** The network's answer on deleting these messages of Ann's chat. */
const deletable = (
  messageIds: ReadonlyArray<string>,
  allowed: { canForAll: boolean; canForSelf: boolean },
  goesWith: ReadonlyArray<string> = [],
) =>
  Message.LoadedDeletable({
    chatId: 'a:1',
    messageIds,
    allowed: Option.some({ ...allowed, goesWith }),
  })

test('deleting asks first, then deletes for everyone or only here', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn).send(
      Message.ClickedDelete({ chatId: 'a:1', messageIds: ['2097152'] }),
    )
    expect(Option.getOrUndefined(s.model.deleting)?.forAll).toBe(true)
    s.resolve(
      LoadDeletable,
      deletable(['2097152'], { canForAll: true, canForSelf: true }),
    )
    s.send(Message.ToggledDeleteForAll()).send(Message.ConfirmedDelete())
    expect(pendingArgs(s, 'DeleteChosen')).toMatchObject([
      { accountId: 'a', chatId: 'a:1', messageIds: ['2097152'], revoke: false },
    ])
    expect(s.model.faces.find(item => item.id === 'a:1')?.lines).toHaveLength(1)
    s.resolve(StoreSettings, quiet).resolve(DeleteChosen, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the box for the others’ copy stays as it was left, for messages alone', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const ask = (allowed: { canForAll: boolean; canForSelf: boolean }) => {
      s.send(Message.ClickedDelete({ chatId: 'a:1', messageIds: ['2097152'] }))
      s.resolve(LoadDeletable, deletable(['2097152'], allowed))
      return Option.getOrUndefined(s.model.deleting)?.forAll
    }
    const choice = { canForAll: true, canForSelf: true }
    s.given(openAnn)
    expect(ask(choice)).toBe(true)
    // Not a choice yet: the dialog is closed again.
    s.send(Message.ToggledDeleteForAll()).send(Message.ClosedDeleteDialog())
    expect(ask(choice)).toBe(true)
    s.send(Message.ToggledDeleteForAll()).send(Message.ConfirmedDelete())
    s.resolve(StoreSettings, quiet).resolve(DeleteChosen, quiet)
    expect(s.model.settings.deleteForAll).toBe(false)
    expect(ask(choice)).toBe(false)
    s.send(Message.ClosedDeleteDialog())
    // Where a message goes for everyone or not at all, there is no choice,
    // and none is remembered.
    expect(ask({ canForAll: true, canForSelf: false })).toBe(true)
    s.send(Message.ConfirmedDelete()).resolve(DeleteChosen, quiet)
    expect(s.model.settings.deleteForAll).toBe(false)
    expect(ask(choice)).toBe(false)
    s.send(Message.ToggledDeleteForAll()).send(Message.ConfirmedDelete())
    s.resolve(StoreSettings, quiet).resolve(DeleteChosen, quiet)
    expect(ask(choice)).toBe(true)
    s.send(Message.ClosedDeleteDialog())
    // A whole chat asks anew each time.
    s.send(Message.ClickedDeleteListed({ chatId: 'a:1' }))
    expect(Option.getOrUndefined(s.model.deletingChat)?.revoke).toBe(false)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the delete dialog offers what the network allows for these messages', () => {
  const answered = (allowed: { canForAll: boolean; canForSelf: boolean }) =>
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(openAnn).send(
        Message.ClickedDelete({ chatId: 'a:1', messageIds: ['2097152'] }),
      )
      expect(Option.getOrUndefined(s.model.deleting)?.asking).toBe(true)
      s.resolve(LoadDeletable, deletable(['2097152'], allowed))
      return Option.getOrUndefined(s.model.deleting)
    }).pipe(Effect.scoped, Effect.runSync)
  // Messenger: its own messages, for everyone and no other way.
  expect(answered({ canForAll: true, canForSelf: false })).toMatchObject({
    asking: false,
    forAll: true,
    canForSelf: false,
  })
  // WhatsApp: another's message, only here.
  expect(answered({ canForAll: false, canForSelf: true })).toMatchObject({
    forAll: false,
    canForAll: false,
  })
  // Messenger: another's message, not at all.
  expect(answered({ canForAll: false, canForSelf: false })).toMatchObject({
    forAll: false,
    canForAll: false,
    canForSelf: false,
  })
})

test('what a deletion takes along is said first, and goes too', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn).send(
      Message.ClickedDelete({ chatId: 'a:1', messageIds: ['2097152'] }),
    )
    s.resolve(
      LoadDeletable,
      deletable(['2097152'], { canForAll: true, canForSelf: false }, [
        '1048576',
        '2097152',
      ]),
    )
    expect(Option.getOrUndefined(s.model.deleting)?.goesWith).toEqual([
      '1048576',
    ])
    s.send(Message.ConfirmedDelete())
    expect(pendingArgs(s, 'DeleteChosen')).toMatchObject([
      { messageIds: ['2097152', '1048576'], revoke: true },
    ])
    expect(s.model.faces.find(item => item.id === 'a:1')?.lines).toEqual([])
    s.resolve(DeleteChosen, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the delete dialog names the other files that go', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(openAnn, {
        deleting: () =>
          Option.some({
            chatId: 'a:1',
            messageIds: ['2097152'],
            forAll: true,
            canForAll: true,
            canForSelf: false,
            goesWith: ['1048576', '3145728'],
            asking: false,
          }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('dialog', { name: 'Delete message' }))
      .toHaveText(/came with 2 other files/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a refused edit or deletion is taken back', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn)
    const linesNow = () =>
      s.model.faces.find(item => item.id === 'a:1')?.lines ?? []
    const before = linesNow()
    s.send(Message.ClickedEdit({ chatId: 'a:1', messageId: '2097152' }))
      .send(Message.UpdatedDraft({ value: 'Too late' }))
      .send(Message.ClickedSend())
    const old = before.filter(item => item.id === '2097152')
    expect(pendingArgs(s, 'EditMessage')).toMatchObject([{ before: old }])
    s.resolve(
      EditMessage,
      Message.FailedChange({
        chatId: 'a:1',
        before: old,
        error: 'Too old to edit',
      }),
    )
    expect(linesNow()).toEqual(before)
    expect(s.model.error).toBe('Too old to edit')

    // The first and the last come back where they stood.
    s.send(
      Message.ClickedDelete({
        chatId: 'a:1',
        messageIds: before.map(item => item.id ?? ''),
      }),
    )
    s.resolve(
      LoadDeletable,
      deletable(
        before.map(item => item.id ?? ''),
        { canForAll: true, canForSelf: true },
      ),
    )
    s.send(Message.ConfirmedDelete())
    expect(linesNow()).toEqual([])
    expect(pendingArgs(s, 'DeleteChosen')).toMatchObject([{ before }])
    s.resolve(
      DeleteChosen,
      Message.FailedChange({
        chatId: 'a:1',
        before,
        error: 'Not allowed',
      }),
    )
    expect(linesNow()).toEqual(before)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a refused pin is taken back', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn)
      .send(
        Message.ClickedPinMessage({
          chatId: 'a:1',
          messageId: '1048576',
          pinned: true,
        }),
      )
      .resolve(
        SetMessagePinned,
        Message.FailedPinMessage({
          chatId: 'a:1',
          messageId: '1048576',
          pinned: true,
          error: 'Not allowed',
        }),
      )
      .resolve(LoadPinned, Message.LoadedPinned({ chatId: 'a:1' }))
    expect(s.model.pinnedBar['a:1']).toBeUndefined()
    expect(
      s.model.faces.find(item => item.id === 'a:1')?.lines[0]?.pinned,
    ).toBe(false)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a refused reaction is taken back', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn).send(
      Message.ClickedReaction({
        chatId: 'a:1',
        messageId: '1048576',
        emoji: '🔥',
      }),
    )
    const reactions = () =>
      s.model.faces.find(item => item.id === 'a:1')?.lines[0]?.reactions
    expect(reactions()).toEqual([{ emoji: '🔥', count: 1, chosen: true }])
    s.resolve(
      React,
      Message.FailedReaction({
        chatId: 'a:1',
        messageId: '1048576',
        reactions: [],
        error: 'REACTION_INVALID',
      }),
    ).resolve(FindReactionEffect, quiet)
    expect(reactions()).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('selected messages forward to the chat picked, which opens', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn)
      .send(Message.ClickedSelect({ chatId: 'a:1', messageId: '1048576' }))
      .send(Message.ToggledSelected({ messageId: '2097152' }))
    expect(Option.getOrUndefined(s.model.selection)?.ids).toEqual([
      '1048576',
      '2097152',
    ])
    s.send(
      Message.ClickedForward({
        chatId: 'a:1',
        messageIds: ['1048576', '2097152'],
      }),
    )
      // The picker asks for Saved Messages, which it offers first.
      .resolve(ListSavedMessages, Message.ListedSavedMessages(savedChat))
      .send(Message.ChoseForwardChat({ chatId: 'a:2' }))
      .resolve(LoadHistory, Message.LoadedHistory({ id: 'a:2', lines: [] }))
    expect(pendingArgs(s, 'ForwardAcross')).toMatchObject([
      {
        job: 'f1',
        from: { accountId: 'a', chatId: 'a:1' },
        to: { accountId: 'a', chatId: 'a:2' },
        lines: [{ id: '1048576' }, { id: '2097152' }],
      },
    ])
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('a:2')
    expect(Option.isNone(s.model.selection)).toBe(true)
    s.resolve(
      ForwardAcross,
      Message.FinishedForward({
        job: 'f1',
        sent: [
          line('3', 'Hello there', { mine: true, forward: { from: 'Ann' } }),
        ],
        failed: [],
      }),
    )
      .resolve(WatchForward, Message.GotForwardStage({ job: 'f1' }))
      .resolve(LoadBots, quiet)
    // It shows in the chat it opened: nothing more to say.
    expect(s.model.forwards).toEqual([])
    expect(s.model.notice).toBe('')
    expect(
      s.model.faces.find(item => item.id === 'a:2')?.lines[0]?.forward?.from,
    ).toBe('Ann')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a found message opens its chat on the history around it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.UpdatedQuery({ value: 'invoice' }))
      .send(Message.SearchPaused({ query: 'invoice' }))
    expect(pendingArgs(s, 'SearchTelegram')).toEqual([
      { accountId: 'a', query: 'invoice' },
    ])
    s.resolve(
      SearchTelegram,
      Message.FoundChats({
        accountId: 'a',
        query: 'invoice',
        chats: [],
        messages: [{ chatId: 'a:2', line: line('7340032', 'the invoice') }],
      }),
    )
    expect(s.model.search.messages).toHaveLength(1)
    s.send(Message.ClickedFoundMessage({ chatId: 'a:2', messageId: '7340032' }))
    // No newest page races the page around the message.
    expect(pendingArgs(s, 'LoadHistory')).toEqual([])
    s.resolve(
      LoadAround,
      Message.LoadedAround({
        id: 'a:2',
        messageId: '7340032',
        lines: [line('6291456', 'before'), line('7340032', 'the invoice')],
        oldestId: '6291456',
        newest: false,
      }),
    )
      .resolve(LoadBots, quiet)
      .resolve(MarkRead, quiet)
    const team = s.model.faces.find(item => item.id === 'a:2')
    expect(team?.newer).toBe('Idle')
    expect(Option.getOrUndefined(s.model.jump)?.messageId).toBe('7340032')
    // A live message waits until the thread pages forward to it.
    s.send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.NewLine({ chatId: 'a:2', line: line('8388608', 'later') }),
        ],
      }),
    )
    expect(s.model.faces.find(item => item.id === 'a:2')?.lines).toHaveLength(2)
    s.send(Message.ScrolledThreadEnd({ id: 'a:2' }))
    expect(pendingArgs(s, 'LoadNewer')).toEqual([
      { accountId: 'a', chatId: 'a:2', after: '7340032' },
    ])
    s.resolve(
      LoadNewer,
      Message.LoadedNewer({
        id: 'a:2',
        lines: [line('8388608', 'later')],
        complete: true,
      }),
    ).resolve(MarkRead, quiet)
    const joined = s.model.faces.find(item => item.id === 'a:2')
    expect(joined?.newer).toBeUndefined()
    expect(joined?.lines.map(item => item.text)).toEqual([
      'before',
      'the invoice',
      'later',
    ])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('back at the newest messages, a page asked further up joins nothing', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn).send(
      Message.ClickedFoundMessage({ chatId: 'a:2', messageId: '7340032' }),
    )
    const around = Message.LoadedAround({
      id: 'a:2',
      messageId: '7340032',
      lines: [line('6291456', 'before'), line('7340032', 'the invoice')],
      oldestId: '6291456',
      newest: false,
    })
    const texts = () =>
      s.model.faces
        .find(item => item.id === 'a:2')
        ?.lines.map(item => item.text)
    s.resolve(LoadAround, around)
      .resolve(LoadBots, quiet)
      .resolve(MarkRead, quiet)
    // Pages both ways are on their way when the thread leaves for the end.
    s.send(Message.ScrolledThreadEnd({ id: 'a:2' }))
      .keepPending(LoadNewer)
      .send(Message.ScrolledThread({ id: 'a:2', first: 0, atEnd: false }))
      .keepPending(LoadHistory)
      .send(Message.ClickedScrollDown())
      .keepPending(LoadHistory)
    expect(texts()).toEqual([])
    s.resolve(
      LoadNewer,
      Message.LoadedNewer({
        id: 'a:2',
        lines: [line('8388608', 'after')],
        complete: false,
      }),
    ).resolve(
      LoadHistory,
      Message.LoadedHistory({
        id: 'a:2',
        lines: [line('5242880', 'long ago')],
        older: true,
        before: '6291456',
        oldestId: '5242880',
      }),
    )
    expect(texts()).toEqual([])
    s.resolve(
      LoadHistory,
      Message.LoadedHistory({
        id: 'a:2',
        lines: [line('9437184', 'newest')],
        oldestId: '9437184',
      }),
    ).resolve(MarkRead, quiet)
    expect(texts()).toEqual(['newest'])
    expect(s.model.faces.find(item => item.id === 'a:2')?.newer).toBeUndefined()
  }).pipe(Effect.scoped, Effect.runSync)
})

/** A channel post Ann forwarded, and where Telegram says it came from. */
const newsPost = {
  from: 'News',
  source: 'chat:-100',
  origin: 'Channel',
  chatId: '-100',
  messageId: '5242880',
} as const

/** Ann's chat with the post, and a copy of a hidden user's message. */
const withForwards: Model = UiStruct.evolve(openAnn, {
  faces: openAnn.faces.map(item =>
    item.id === 'a:1'
      ? {
          ...item,
          lines: [
            ...item.lines,
            line('3145728', 'Big news', { forward: newsPost }),
            line('4194304', 'psst', {
              forward: { from: 'Bob', origin: 'Hidden' },
            }),
          ],
        }
      : item,
  ),
})

const goToOriginal = (name: string) =>
  HtmlLocator.role('button', {
    name: `Go to the original message from ${name}`,
  })

test('"Forwarded from" asks the client where it goes; a hidden account says so', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(withForwards)
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(goToOriginal('News'))
      .toHaveText('Forwarded from News')
      .click(goToOriginal('Bob'))
    expect(pendingArgs(s, 'FollowForward')).toEqual([
      { accountId: 'a', forward: { from: 'Bob', origin: 'Hidden' } },
    ])
    s.resolve(
      FollowForward,
      Message.FoundForwardTarget({
        accountId: 'a',
        target: ForwardTarget.Notice({
          reason: 'The account was hidden by the user',
        }),
      }),
    )
      .expect(notice('The account was hidden by the user'))
      .toExist()
      // The chat stays open.
      .expect(goToOriginal('News'))
      .toExist()
    expect(s.pending).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('"Forwarded from" opens the original post, in a channel not joined too', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withForwards).send(
      Message.ClickedForwardedFrom({ forward: newsPost }),
    )
    expect(pendingArgs(s, 'FollowForward')).toEqual([
      { accountId: 'a', forward: newsPost },
    ])
    s.resolve(
      FollowForward,
      Message.FoundForwardTarget({
        accountId: 'a',
        target: ForwardTarget.Message({
          face: face('a:-100', {
            title: 'News',
            kind: 'Channel',
            order: '0',
            preview: 'Big news',
          }),
          messageId: '5242880',
        }),
      }),
    )
    // The channel joins the list as a preview and opens on the history
    // around the post; no newest page races it.
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('a:-100')
    expect(s.model.accounts[0]?.chats).toContainEqual({
      id: 'a:-100',
      title: 'News',
      kind: 'Channel',
    })
    expect(pendingArgs(s, 'LoadHistory')).toEqual([])
    expect(pendingArgs(s, 'LoadAround')).toEqual([
      { accountId: 'a', chatId: 'a:-100', messageId: '5242880' },
    ])
    // In no list of the account's, it may be a channel not joined: the
    // client says, and Join takes the composer's place (join.ts).
    expect(pendingArgs(s, 'LoadMembership')).toEqual([
      { accountId: 'a', chatId: 'a:-100' },
    ])
    s.resolve(
      LoadMembership,
      Message.LoadedMembership({
        accountId: 'a',
        chatId: 'a:-100',
        membership: {
          member: false,
          canJoin: true,
          request: false,
          joinToSend: true,
        },
      }),
    )
    s.resolve(
      LoadAround,
      Message.LoadedAround({
        id: 'a:-100',
        messageId: '5242880',
        lines: [line('4194304', 'older'), line('5242880', 'Big news')],
        oldestId: '4194304',
        newest: false,
      }),
    ).resolve(MarkRead, quiet)
    expect(Option.getOrUndefined(s.model.jump)).toMatchObject({
      chatId: 'a:-100',
      messageId: '5242880',
    })
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a Saved Messages copy\'s "Forwarded from" opens the sender\'s chat when the message is gone', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const copy = {
      from: 'Cid',
      source: 'user:12',
      origin: 'User',
      savedChatId: '12',
      savedMessageId: '1048576',
    } as const
    s.given(
      UiStruct.evolve(signedIn, {
        accounts: [
          {
            ...account,
            chats: [
              ...account.chats,
              { id: 'a:5', title: 'Saved Messages', kind: 'Saved' },
            ],
          },
        ],
        maybeOpenChatId: Option.some('a:5'),
        faces: [
          ...signedIn.faces,
          face('a:5', {
            kind: 'Saved',
            history: 'Loaded',
            lines: [line('2097152', 'saved', { mine: true, forward: copy })],
          }),
        ],
      }),
    ).send(Message.ClickedForwardedFrom({ forward: copy }))
    expect(pendingArgs(s, 'FollowForward')).toEqual([
      { accountId: 'a', forward: copy },
    ])
    s.resolve(
      FollowForward,
      Message.FoundForwardTarget({
        accountId: 'a',
        target: ForwardTarget.Chat({
          face: face('a:12', { title: 'Cid', kind: 'Dialog', order: '7' }),
        }),
      }),
    )
    // Cid's chat opens at its newest, with his last seen.
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('a:12')
    expect(pendingArgs(s, 'LoadAround')).toEqual([])
    s.resolve(LoadPresence, quiet)
      .resolve(LoadBots, quiet)
      .resolve(
        LoadHistory,
        Message.LoadedHistory({ id: 'a:12', lines: [line('9437184', 'hey')] }),
      )
      .resolve(MarkRead, quiet)
    expect(Option.isNone(s.model.jump)).toBe(true)
    // An answer for an account no longer shown opens nothing.
    s.send(
      Message.FoundForwardTarget({
        accountId: 'b',
        target: ForwardTarget.Notice({ reason: 'nope' }),
      }),
    )
    expect(s.model.notice).toBe('')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the Archive opens whole, whatever was searched for', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(UiStruct.evolve(initialModel, { query: 'nowhere' })).send(
      Message.ClickedArchive(),
    )
    expect([s.model.archiveOpen, s.model.query]).toEqual([true, ''])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('pin, archive and mute change the chat at once and in Telegram', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.OpenedChatMenu({ chatId: 'a:1', x: 0, y: 0 }))
      .send(Message.ClickedPinChat({ chatId: 'a:1', pinned: true }))
    expect(pendingArgs(s, 'ChangeChat')).toEqual([
      { accountId: 'a', chatId: 'a:1', change: 'Pin', archived: false },
    ])
    s.resolve(ChangeChat, quiet)
    expect(s.model.faces.find(item => item.id === 'a:1')?.pinned).toBe(true)
    s.send(
      Message.ClickedArchiveChat({ chatId: 'a:1', archived: true }),
    ).resolve(ChangeChat, quiet)
    const archived = s.model.faces.find(item => item.id === 'a:1')
    expect(archived?.archived).toBe(true)
    expect(archived?.pinned).toBe(false)
    s.send(Message.ClickedMuteChat({ chatId: 'a:2', muted: true })).resolve(
      ChangeChat,
      quiet,
    )
    expect(s.model.faces.find(item => item.id === 'a:2')?.muted).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('ghost mode sends no read receipts and is kept', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn).send(Message.ToggledGhost())
    expect(pendingArgs(s, 'StoreSettings')).toEqual([
      {
        json: JSON.stringify({ ghost: true, ghostChats: [], streamer: false }),
      },
    ])
    s.resolve(StoreSettings, quiet)
      .send(Message.ClickedChat({ id: 'a:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'a:1',
          lines: [line('1048576', 'unread')],
        }),
      )
    // Without ghost mode the newest messages would be marked read here.
    expect(pendingArgs(s, 'MarkRead')).toEqual([])
    s.resolve(LoadBots, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the end of the list and a search ask Instagram for its older chats', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given({
      ...signedIn,
      accounts: [
        ...signedIn.accounts,
        { id: 'ig', title: 'Ann', network: 'instagram' as const, chats: [] },
      ],
    }).send(Message.ScrolledChatListEnd())
    // Telegram has its whole list.
    expect(pendingArgs(s, 'MoreChats')).toEqual([
      { accountId: 'ig', all: false },
    ])
    s.resolve(MoreChats, quiet)
      .send(Message.UpdatedQuery({ value: 'bob' }))
      .send(Message.SearchPaused({ query: 'bob' }))
    expect(pendingArgs(s, 'MoreChats')).toEqual([
      { accountId: 'ig', all: true },
    ])
    s.resolve(MoreChats, quiet)
    // Its search looks through the messages this device has.
    expect(pendingArgs(s, 'SearchTelegram').length).toBe(2)
    for (const accountId of ['a', 'ig']) {
      s.resolve(
        SearchTelegram,
        Message.FoundChats({
          accountId,
          query: 'bob',
          chats: [],
          messages: [],
        }),
      )
    }
    expect(s.pending).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('back after a while, or on another network, Telegram reconnects', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ChangedVisibility({ visible: false, at: 1_000 }))
      .send(Message.ChangedVisibility({ visible: true, at: 4_000 }))
    // Away for a moment: the connections stay.
    expect(pendingArgs(s, 'NetworkChanged')).toEqual([])
    s.send(Message.ChangedVisibility({ visible: false, at: 10_000 }))
      .send(Message.ChangedVisibility({ visible: false, at: 12_000 }))
      .send(Message.ChangedVisibility({ visible: true, at: 21_000 }))
    expect(pendingArgs(s, 'NetworkChanged')).toEqual([{ accountId: 'a' }])
    s.resolve(NetworkChanged, quiet)
      .send(Message.ChangedConnectivity({ online: false }))
      .send(Message.ChangedConnectivity({ online: true }))
    expect(pendingArgs(s, 'NetworkChanged')).toEqual([{ accountId: 'a' }])
    s.resolve(NetworkChanged, quiet).send(Message.ChangedNetwork())
    expect(pendingArgs(s, 'NetworkChanged')).toEqual([{ accountId: 'a' }])
    s.resolve(NetworkChanged, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('live edits keep the earlier text and deletes keep a copy', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn).send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.Edited({
            chatId: 'a:1',
            messageId: '1048576',
            text: 'Hello, edited',
          }),
          LiveEvent.Reactions({
            chatId: 'a:1',
            messageId: '1048576',
            reactions: [{ emoji: '👍', count: 3, chosen: false }],
          }),
          LiveEvent.Deleted({
            chatId: 'a:1',
            messageIds: ['1048576', '2097152'],
            kept: ['1048576'],
          }),
          LiveEvent.Connection({ state: 'Updating' }),
        ],
      }),
    )
    const lines = s.model.faces.find(item => item.id === 'a:1')?.lines ?? []
    expect(lines).toHaveLength(1)
    expect(lines[0]?.text).toBe('Hello, edited')
    expect(lines[0]?.earlier).toEqual(['Hello there'])
    expect(lines[0]?.deleted).toBe(true)
    expect(lines[0]?.reactions?.[0]?.count).toBe(3)
    expect(s.model.connection['a']).toBe('Updating')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a message whose timer ran out stays, marked expired, mine too', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn).send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.Deleted({
            chatId: 'a:1',
            messageIds: ['1048576', '2097152'],
            kept: ['1048576', '2097152'],
            expired: ['1048576'],
          }),
        ],
      }),
    )
    const lines = s.model.faces.find(item => item.id === 'a:1')?.lines ?? []
    expect(lines.map(line => [line.id, line.deleted, line.expired])).toEqual([
      ['1048576', true, true],
      ['2097152', true, undefined],
    ])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('an expired message says so quietly, and can be deleted here', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(openAnn, {
        faces: faces =>
          faces.map(item => ({
            ...item,
            lines: item.lines.map(line =>
              line.id === '1048576'
                ? { ...line, deleted: true, expired: true }
                : line,
            ),
          })),
        messageMenu: Option.some({
          chatId: 'a:1',
          messageId: '1048576',
          x: 10,
          y: 10,
          actions: Option.some({
            canEdit: false,
            canDeleteForAll: false,
            canDeleteForSelf: true,
            canReply: false,
            canTranslate: false,
            canPin: false,
            reactions: [],
          }),
        }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/expired/)
      .expect(HtmlLocator.role('menuitem', { name: 'Delete' }))
      .toExist()
      .expect(HtmlLocator.role('menuitem', { name: 'Reply' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('photos picked together go as one album, with the reply', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const photo = (name: string) =>
      new File(['x'], name, { type: 'image/jpeg' })
    s.given(
      UiStruct.evolve(openAnn, {
        reply: Option.some({ chatId: 'a:1', messageId: '1048576' }),
      }),
    )
      .send(
        Message.OpenedSendPreview({
          chatId: 'a:1',
          items: ['a.jpg', 'b.jpg'].map((name, key) => ({
            key,
            file: photo(name),
            kind: 'picture' as const,
            url: '',
          })),
        }),
      )
      .send(Message.ClickedSendFiles())
    const [args] = pendingArgs(s, 'SendAlbum')
    expect(args?.replyTo).toBe('1048576')
    expect(args?.files).toHaveLength(2)
    s.resolve(SendAlbum, Message.SentAlbum({ id: 'a:1', lines: [] }))
      .resolve(LookAtOutgoing, Message.SawOutgoing({ id: '' }))
      .resolve(LookAtOutgoing, Message.SawOutgoing({ id: '' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the sticker panel loads the packs and sends a sticker', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const sticker = {
      fileId: 5,
      emoji: '😀',
      mime: 'image/webp',
      width: 512,
      height: 512,
      setId: '77',
    }
    s.given(openAnn)
      .send(Message.ClickedEmoji())
      .send(Message.ClickedComposerTab({ tab: 'Stickers' }))
      .resolve(
        LoadShelf,
        Message.LoadedShelf({ shelf: { saved: [], recent: [] } }),
      )
      .resolve(
        LoadStickers,
        Message.LoadedStickers({
          accountId: 'a',
          packs: [],
          recent: [sticker],
        }),
      )
    expect(s.model.stickers.status).toBe('Loaded')
    expect(pendingArgs(s, 'LoadFile')).toEqual([
      { accountId: 'a', fileId: 5, mime: 'image/webp', key: 'a:5' },
    ])
    s.resolve(LoadFile, Message.LoadedFile({ key: 'a:5', url: 'blob:sticker' }))
    s.send(Message.ClickedSticker({ sticker }))
    expect(pendingArgs(s, 'SendSticker')).toEqual([
      { accountId: 'a', chatId: 'a:1', sticker },
    ])
    expect(s.model.composerTool).toBe('Closed')
    s.resolve(
      SendSticker,
      Message.SentMessage({
        id: 'a:1',
        line: line('4194304', '', { mine: true }),
      }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Save in the Android app copies the file to Downloads', () => {
  const bridge = { saveLater: () => undefined }
  Reflect.set(globalThis, 'CrmAndroid', bridge)
  try {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(
        UiStruct.evolve(openAnn, {
          faces: [
            face('a:1', {
              lines: [
                line('1048576', '', {
                  media: {
                    kind: 'videoNote',
                    fileId: 9,
                    width: 240,
                    height: 240,
                    duration: 3,
                    name: '',
                    mime: 'video/mp4',
                    size: 10,
                    caption: '',
                    secret: false,
                    spoiler: false,
                  },
                }),
              ],
            }),
          ],
        }),
      ).send(Message.ClickedSaveMedia({ chatId: 'a:1', messageId: '1048576' }))
      expect(pendingArgs(s, 'SaveToDevice')).toEqual([
        {
          accountId: 'a',
          fileId: 9,
          name: 'videoNote-1048576.mp4',
          mime: 'video/mp4',
        },
      ])
      s.resolve(
        SaveToDevice,
        Message.SavedToDevice({ where: 'Download/videoNote-1048576.mp4' }),
      )
      expect(s.model.notice).toBe('Saved to Download/videoNote-1048576.mp4')
    }).pipe(Effect.scoped, Effect.runSync)
  } finally {
    Reflect.deleteProperty(globalThis, 'CrmAndroid')
  }
})

test("the Android app saves from the viewer's Save and a document's download too", () => {
  Reflect.set(globalThis, 'CrmAndroid', { saveLater: () => undefined })
  try {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(
        UiStruct.evolve(openAnn, {
          faces: [
            face('a:1', {
              lines: [
                line('1048576', '', {
                  media: {
                    kind: 'document',
                    fileId: 7,
                    width: 0,
                    height: 0,
                    duration: 0,
                    name: 'notes.pdf',
                    mime: 'application/pdf',
                    size: 100_000_000,
                    caption: '',
                    secret: false,
                    spoiler: false,
                  },
                }),
              ],
            }),
          ],
        }),
      )
        // A document's download goes to Downloads, whatever its size.
        .send(Message.ClickedMedia({ fileId: 7, mime: 'application/pdf' }))
      expect(pendingArgs(s, 'SaveToDevice')).toEqual([
        {
          accountId: 'a',
          fileId: 7,
          name: 'notes.pdf',
          mime: 'application/pdf',
        },
      ])
      expect(pendingArgs(s, 'LoadFile')).toEqual([])
      s.resolve(
        SaveToDevice,
        Message.SavedToDevice({ where: 'Download/notes.pdf' }),
      )
        // The viewer's Save and a file's "tap to save" too.
        .send(Message.ClickedSaveFile({ fileId: 7, name: 'notes.pdf' }))
      expect(pendingArgs(s, 'SaveToDevice')).toEqual([
        {
          accountId: 'a',
          fileId: 7,
          name: 'notes.pdf',
          mime: 'application/pdf',
        },
      ])
      s.resolve(
        SaveToDevice,
        Message.SavedToDevice({ where: 'Download/notes.pdf' }),
      )
    }).pipe(Effect.scoped, Effect.runSync)
  } finally {
    Reflect.deleteProperty(globalThis, 'CrmAndroid')
  }
})

/** Ann's chat with one big document, `archive.bin` (file 7). */
const bigDocument: Model = UiStruct.evolve(openAnn, {
  faces: [
    face('a:1', {
      history: 'Loaded',
      lines: [
        line('1048576', '', {
          media: {
            kind: 'document',
            fileId: 7,
            width: 0,
            height: 0,
            duration: 0,
            name: 'archive.bin',
            mime: 'application/octet-stream',
            size: 100_000_000,
            caption: '',
            secret: false,
            spoiler: false,
          },
        }),
      ],
    }),
  ],
})

test('the desktop app saves a document of any size to Downloads, with its progress', () => {
  Reflect.set(globalThis, '__TAURI_INTERNALS__', {
    invoke: () => Promise.resolve(null),
  })
  try {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      const download = HtmlLocator.role('button', {
        name: 'Download archive.bin',
      })
      s.given(bigDocument)
        .expectMount(SwipeGestures({ back: true, reply: true }))
        .expectMount(WatchThread({ first: '1048576' }))
        .expectMount(EmojiField({ text: '' }))
        .expectMount(RecordButton({}))
        .expect(HtmlLocator.role('progressbar'))
        .toBeAbsent()
        // While TDLib downloads it, the file's button shows how far it is.
        .given(
          UiStruct.evolve(bigDocument, {
            transfers: {
              'a:7': { done: 25_000_000, total: 100_000_000, upload: false },
            },
          }),
        )
        .expectMount(SwipeGestures({ back: true, reply: true }))
        .expectMount(WatchThread({ first: '1048576' }))
        .expectMount(EmojiField({ text: '' }))
        .expectMount(RecordButton({}))
        .expect(HtmlLocator.role('progressbar', { name: 'Downloading' }))
        .toHaveAttribute('aria-valuenow', '25')
        .click(download)
      // TDLib's copy goes to Downloads; the page never loads its bytes.
      expect(pendingArgs(s, 'SaveToDevice')).toEqual([
        {
          accountId: 'a',
          fileId: 7,
          name: 'archive.bin',
          mime: 'application/octet-stream',
        },
      ])
      expect(pendingArgs(s, 'LoadFile')).toEqual([])
      s.resolve(
        SaveToDevice,
        Message.SavedToDevice({ where: 'Downloads/archive.bin' }),
      )
        .expect(HtmlLocator.role('status'))
        .toHaveText('Saved to Downloads/archive.bin')
    }).pipe(Effect.scoped, Effect.runSync)
  } finally {
    Reflect.deleteProperty(globalThis, '__TAURI_INTERNALS__')
  }
})

test("the desktop app saves from the viewer's Save and the message menu too", () => {
  Reflect.set(globalThis, '__TAURI_INTERNALS__', {
    invoke: () => Promise.resolve(null),
  })
  try {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      const saving = {
        accountId: 'a',
        fileId: 7,
        name: 'archive.bin',
        mime: 'application/octet-stream',
      }
      s.given(bigDocument).send(
        Message.ClickedSaveFile({ fileId: 7, name: 'archive.bin' }),
      )
      expect(pendingArgs(s, 'SaveToDevice')).toEqual([saving])
      s.resolve(
        SaveToDevice,
        Message.SavedToDevice({ where: 'Downloads/archive.bin' }),
      ).send(Message.ClickedSaveMedia({ chatId: 'a:1', messageId: '1048576' }))
      expect(pendingArgs(s, 'SaveToDevice')).toEqual([saving])
      expect(pendingArgs(s, 'LoadFile')).toEqual([])
      s.resolve(
        SaveToDevice,
        Message.SavedToDevice({ where: 'Downloads/archive (1).bin' }),
      )
      expect(s.model.notice).toBe('Saved to Downloads/archive (1).bin')
    }).pipe(Effect.scoped, Effect.runSync)
  } finally {
    Reflect.deleteProperty(globalThis, '__TAURI_INTERNALS__')
  }
})

test('a login the network ended says so, and its chats stay', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        browserOnline: () => false,
        connection: { a: 'LoggedOut' },
        faces: [face('a:1', { order: '10' })],
      }),
    )
      .expect(HtmlLocator.role('status', { name: 'Connection' }))
      .toHaveText('Logged out. Log in again under Accounts in the menu.')
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(3)
  }).pipe(Effect.scoped, Effect.runSync)
})

test.each([
  ['Replaced', /in use somewhere else/],
  ['Banned', /temporarily banned/],
  ['Outdated', /too old to connect/],
  ['Refused', /was refused/],
] as const)('a connection the network ended as %s says why', (state, why) => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        browserOnline: () => false,
        connection: { a: state },
        faces: [face('a:1', { order: '10' })],
      }),
    )
      .expect(HtmlLocator.role('status', { name: 'Connection' }))
      .toHaveText(why)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the list shows the connection, pinned chats first, and the Archive', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        connection: { a: 'Updating' },
        faces: [
          face('a:1', { order: '10', pinned: true }),
          face('a:2', { order: '20' }),
          face('a:3', { order: '5', archived: true }),
        ],
      }),
    )
      .expect(HtmlLocator.role('status', { name: 'Connection' }))
      .toHaveText(/Updating…/)
      .expect(HtmlLocator.role('img', { name: 'Pinned' }))
      .toExist()
      // The Archive is not a row on the list: the menu opens it.
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(2)
      .expect(HtmlLocator.role('button', { name: 'Archived chats' }))
      .toBeAbsent()
      .click(HtmlLocator.role('button', { name: 'Menu' }))
      .click(HtmlLocator.role('button', { name: 'Archived chats' }))
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(1)
      .expect(HtmlLocator.role('listitem'))
      .toHaveText(/Old friend/)
      .fireCustomEvent('crm:back')
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(2)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('an open chat shows loading, failure with Retry, and no messages', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const opened = (history: 'Loading' | 'Failed' | 'Loaded') =>
      UiStruct.evolve(signedIn, {
        maybeOpenChatId: Option.some('a:1'),
        faces: [face('a:1', { history })],
      })
    s.given(opened('Loading'))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('status', { name: 'Loading messages' }))
      .toExist()
      .given(opened('Failed'))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('alert'))
      .toHaveText(/Could not load messages/)
      .given(
        UiStruct.evolve(opened('Failed'), {
          faces: faces =>
            faces.map(item => ({
              ...item,
              historyError: 'Discord refused this connection.',
            })),
        }),
      )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('alert'))
      .toHaveText(/Discord refused this connection\./)
      .click(HtmlLocator.role('button', { name: 'Retry' }))
      .resolve(LoadHistory, Message.LoadedHistory({ id: 'a:1', lines: [] }))
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/No messages here yet/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a message shows its reply, author, reactions and menu', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        maybeOpenChatId: Option.some('a:2'),
        faces: [
          face('a:2', {
            history: 'Loaded',
            lines: [
              line('1048576', 'Question?', {
                sender: { id: 'user:9', name: 'Bob' },
              }),
              line('2097152', 'Answer.', {
                sender: { id: 'user:10', name: 'Cid' },
                reply: {
                  messageId: '1048576',
                  sender: 'Bob',
                  text: 'Question?',
                },
                reactions: [{ emoji: '👍', count: 2, chosen: false }],
                edited: true,
              }),
            ],
          }),
        ],
        messageMenu: Option.some({
          chatId: 'a:2',
          messageId: '2097152',
          x: 10,
          y: 10,
          actions: Option.none(),
        }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Bob/)
      .expect(HtmlLocator.role('button', { name: 'Reply to Bob: Question?' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: '👍 2' }))
      .toExist()
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/edited/)
      .expect(HtmlLocator.role('menu', { name: 'Message menu' }))
      .toHaveText(/Reply/)
      .click(HtmlLocator.role('menuitem', { name: 'Forward' }))
      .resolve(ListSavedMessages, Message.ListedSavedMessages(savedChat))
      .expect(HtmlLocator.role('dialog', { name: 'Forward to' }))
      .toHaveText(/Saved Messages/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('formatting, links, spoilers and emoji show as Telegram shows them', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        maybeOpenChatId: Option.some('a:1'),
        faces: [
          face('a:1', {
            history: 'Loaded',
            lines: [
              line('1048576', 'bold link secret 👍', {
                entities: [
                  { offset: 0, length: 4, type: 'bold' },
                  {
                    offset: 5,
                    length: 4,
                    type: 'textUrl',
                    url: 'https://telegram.org',
                  },
                  { offset: 10, length: 6, type: 'spoiler' },
                ],
              }),
              // One emoji with Telegram's animation, and two emoji alone.
              line('2097152', '😀', {
                bigEmoji: {
                  fileId: 5,
                  mime: 'application/x-tgsticker',
                  width: 512,
                  height: 512,
                },
              }),
              line('3145728', '🎉🎉'),
              // Only a username is an address: t.me/news is not the tag's.
              line('4194304', 'ask @ann of #news', {
                entities: [
                  { offset: 4, length: 4, type: 'mention' },
                  { offset: 12, length: 5, type: 'mention' },
                ],
              }),
            ],
          }),
        ],
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(Locator.tag('strong'))
      .toHaveText('bold')
      .expect(HtmlLocator.role('link', { name: 'link' }))
      .toHaveAttribute('href', 'https://telegram.org')
      .expect(HtmlLocator.role('link', { name: '@ann' }))
      .toHaveAttribute('href', 'https://t.me/ann')
      .expect(HtmlLocator.role('link', { name: '#news' }))
      .toHaveCount(0)
      .expect(Locator.className('tg-spoiler'))
      .toHaveText('secret')
      .expect(HtmlLocator.role('img', { name: '👍' }))
      .toHaveAttribute('src', '/emoji/1f44d.webp')
      .expect(Locator.className('tg-big-emoji'))
      .toHaveCount(2)
      .click(HtmlLocator.role('link', { name: 'link' }))
    expect(pendingArgs(s, 'OpenLink')).toEqual([
      { url: 'https://telegram.org' },
    ])
    s.resolve(OpenLink, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test("the emoji panel has all of Apple's emoji by section, and the ones used last", () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(openAnn, {
        composerTool: 'Emoji',
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('tab', { name: 'Smileys & People' }))
      .toHaveAttribute('aria-selected', 'true')
      .expect(HtmlLocator.role('tab', { name: 'Recent' }))
      .toBeAbsent()
      .click(HtmlLocator.role('tab', { name: 'Flags' }))
      .expect(HtmlLocator.role('button', { name: '🇺🇦' }))
      .toExist()
      .click(HtmlLocator.role('button', { name: '🇺🇦' }))
      .expectMount(EmojiField({ text: '🇺🇦' }))
    expect(pendingArgs(s, 'StoreRecentEmoji')).toEqual([
      { json: JSON.stringify(['🇺🇦']) },
    ])
    s.resolve(StoreRecentEmoji, quiet)
      .expect(HtmlLocator.role('tab', { name: 'Recent' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('custom emoji are asked for once and drawn from their stickers', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const custom = [{ offset: 3, length: 2, type: 'customEmoji', id: '77' }]
    s.given(signedIn)
      .send(Message.ClickedChat({ id: 'a:1' }))
      .resolve(LoadPresence, quiet)
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'a:1',
          lines: [
            line('1048576', 'hi 😎', {
              entities: custom,
              reactions: [{ emoji: '', count: 1, chosen: false, custom: '78' }],
            }),
          ],
        }),
      )
    expect(pendingArgs(s, 'LoadCustomEmoji')).toEqual([
      { accountId: 'a', ids: ['77', '78'] },
    ])
    s.resolve(
      LoadCustomEmoji,
      Message.LoadedCustomEmoji({
        accountId: 'a',
        ids: ['77', '78'],
        emoji: [
          {
            id: '77',
            fileId: 9,
            mime: 'application/x-tgsticker',
            thumbFileId: 10,
            emoji: '😎',
          },
        ],
      }),
    )
    // Its still, then its animation.
    expect(pendingArgs(s, 'LoadFile').map(file => file['fileId'])).toEqual([
      10, 9,
    ])
    // Asked once: an edit with the same emoji asks nothing more.
    s.resolve(MarkRead, quiet)
      .resolve(LoadBots, quiet)
      .resolve(LoadFile, Message.LoadedFile({ key: 'a:10', url: 'blob:still' }))
      .resolve(LoadFile, Message.LoadedFile({ key: 'a:9', url: 'blob:tgs' }))
      .send(
        Message.ReceivedLive({
          accountId: 'a',
          events: [
            LiveEvent.Edited({
              chatId: 'a:1',
              messageId: '1048576',
              text: 'yo 😎',
              entities: custom,
            }),
          ],
        }),
      )
    expect(pendingArgs(s, 'LoadCustomEmoji')).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

// A voice message from Ann, as the thread has it.
const voiceLine = (id: string, extra: Partial<ChatLine> = {}): ChatLine =>
  line(id, '', {
    sender: { id: 'user:9', name: 'Ann' },
    media: {
      kind: 'voice',
      fileId: Number(id.slice(0, 2)),
      width: 0,
      height: 0,
      duration: 4,
      name: '',
      mime: 'audio/ogg',
      size: 1,
      caption: '',
      secret: false,
      spoiler: false,
    },
    ...extra,
  })

const voices: Model = UiStruct.evolve(openAnn, {
  faces: [
    face('a:1', {
      order: '10',
      history: 'Loaded',
      lines: [
        voiceLine('11534336'),
        voiceLine('12582912'),
        line('13631488', '', {
          media: {
            kind: 'video',
            fileId: 13,
            width: 640,
            height: 360,
            duration: 9,
            name: '',
            mime: 'video/mp4',
            size: 1,
            caption: '',
            secret: false,
            spoiler: false,
          },
        }),
        voiceLine('14680064'),
      ],
    }),
  ],
})

test('one thing plays at a time, and a voice message plays on into the next', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const first = {
      chatId: 'a:1',
      messageId: '11534336',
      fileId: 11,
      mime: 'audio/ogg',
      duration: 4,
      kind: 'voice' as const,
      title: 'Ann',
    }
    s.given(voices).send(Message.ClickedPlayAudio({ track: first }))
    // Telegram hears it was played (Ann sees it listened), and its dot goes.
    expect(pendingArgs(s, 'OpenContent')).toEqual([
      { accountId: 'a', chatId: 'a:1', messageId: '11534336' },
    ])
    expect(lineIn(s.model, 'a:1', '11534336')?.media?.listened).toBe(true)
    s.resolve(OpenContent, quiet)
      .resolve(LoadFile, Message.LoadedFile({ key: 'a:11', url: 'blob:11' }))
      // The bar's speed steps 1×, 1.5×, 2×, and back.
      .send(Message.ClickedPlayerRate())
    expect(s.model.playbackRate).toBe(1.5)
    // The first ends: the next voice message plays. Its element reports
    // the end three times (timeupdate, pause, ended); only the first moves
    // on.
    const ended = () =>
      Message.ReportedAudio({
        chatId: 'a:1',
        messageId: '11534336',
        time: 4,
        duration: 4,
        playing: false,
        ended: true,
      })
    s.send(ended())
    expect(Option.getOrUndefined(s.model.audio)?.track.messageId).toBe(
      '12582912',
    )
    expect(pendingArgs(s, 'OpenContent')).toEqual([
      { accountId: 'a', chatId: 'a:1', messageId: '12582912' },
    ])
    s.resolve(OpenContent, quiet)
      .resolve(LoadFile, Message.LoadedFile({ key: 'a:12', url: 'blob:12' }))
      .send(ended())
      .send(ended())
    // The rest of the first one's reports change nothing.
    expect(Option.getOrUndefined(s.model.audio)?.track.messageId).toBe(
      '12582912',
    )
    expect(pendingArgs(s, 'OpenContent')).toEqual([])
    // A video in the viewer pauses it.
    s.send(Message.ClickedViewMedia({ chatId: 'a:1', messageId: '13631488' }))
    expect(Option.getOrUndefined(s.model.audio)?.playing).toBe(false)
    s.resolve(StreamFile, Message.LoadedFile({ key: 'a:13', url: 'blob:13' }))
      .resolve(
        LoadVideoSizes,
        Message.LoadedVideoSizes({ messageId: '13631488', sizes: [] }),
      )
      .send(Message.ClosedViewer())
      // The bar steps back to the first; close stops it.
      .send(Message.ClickedPlayerStep({ step: -1 }))
    expect(Option.getOrUndefined(s.model.audio)?.track.messageId).toBe(
      '11534336',
    )
    s.send(Message.ClickedPlayerClose())
    expect(Option.isNone(s.model.audio)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Esc closes a menu over the profile first, then the profile', () => {
  const beside = UiStruct.evolve(openAnn, {
    profile: Option.some({
      chatId: 'a:5',
      tab: 'media' as const,
      counts: {},
      topics: [],
      items: [],
      status: 'Loaded' as const,
    }),
    reply: Option.some({ chatId: 'a:5', messageId: '1' }),
  })
  const menu = UiStruct.evolve(beside, { headerMenuOpen: true })
  expect(backMessage(menu)).toEqual(Option.some(Message.ClickedHeaderMenu()))
  expect(backMessage(beside)).toEqual(Option.some(Message.ClosedProfile()))
})

test("a voice message played from the profile has the profile's next and previous", () => {
  const model = UiStruct.evolve(openAnn, {
    profile: Option.some({
      chatId: 'a:5',
      tab: 'voice' as const,
      counts: {},
      topics: [],
      // Newest first, as Telegram lists them.
      items: [
        voiceLine('14680064'),
        voiceLine('12582912'),
        voiceLine('11534336'),
      ],
      status: 'Loaded' as const,
    }),
  })
  const track = {
    chatId: 'a:5',
    messageId: '12582912',
    fileId: 12,
    mime: 'audio/ogg',
    duration: 4,
    kind: 'voice' as const,
  }
  expect(adjacentTrack(model, track, 1)?.messageId).toBe('14680064')
  expect(adjacentTrack(model, track, -1)?.messageId).toBe('11534336')
})

test('the viewer plays a video in its own player, and stops the voice playing', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(voices, {
        files: { 'a:13': 'blob:13' },
        viewer: Option.some({ chatId: 'a:1', messageId: '13631488' }),
        audio: Option.some({
          track: {
            chatId: 'a:1',
            messageId: '11534336',
            fileId: 11,
            mime: 'audio/ogg',
            duration: 4,
            kind: 'voice' as const,
            title: 'Ann',
          },
          playing: true,
          time: 1,
          duration: 4,
          seekAt: 0,
          seekNonce: 0,
        }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '11534336' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expectMount(
        NowPlaying({
          title: 'Voice message',
          artist: 'Ann',
          cover: '',
          playing: true,
          time: 1,
          duration: 4,
          rate: 1,
          previous: false,
          next: true,
        }),
      )
      .expectMount(
        PlayAudio({ src: '', playing: true, seekAt: 0, seekNonce: 0, rate: 1 }),
      )
      // Its timeline moves the picture while dragged (viewerVideo.ts).
      .expectMount(ViewerVideo({ src: 'blob:13', rate: 1 }))
    s.mounted(ViewerVideo({ src: 'blob:13', rate: 1 }), { kind: 'playing' })
      .expectMount(
        PlayAudio({
          src: '',
          playing: false,
          seekAt: 0,
          seekNonce: 0,
          rate: 1,
        }),
      )
      .expect(
        Locator.inside(
          HtmlLocator.role('region', { name: 'Player' }),
          HtmlLocator.role('button', { name: 'Play' }),
        ),
      )
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the viewer says a video that could not be loaded does not play, and its Save tries again', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const viewer = HtmlLocator.role('dialog', { name: 'Media viewer' })
    const saving = Locator.inside(
      viewer,
      HtmlLocator.role('button', { name: 'Save video' }),
    )
    s.given(
      UiStruct.evolve(voices, {
        files: { 'a:13': 'failed' },
        viewer: Option.some({ chatId: 'a:1', messageId: '13631488' }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '11534336' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(Locator.inside(viewer, HtmlLocator.role('alert')))
      .toExist()
      .expect(Locator.inside(viewer, HtmlLocator.role('status')))
      .toBeAbsent()
      .click(saving)
      // Loading again: it spins, and no longer says so.
      .expect(Locator.inside(viewer, HtmlLocator.role('status')))
      .toExist()
      .expect(saving)
      .toBeAbsent()
      .resolve(LoadFile, Message.FailedFile({ key: 'a:13' }))
      .expect(saving)
      .toExist()
      .expect(Locator.text('Could not download the file.'))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('in ghost mode playing a voice message tells Telegram nothing', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(voices, {
        settings: { ghost: true, ghostChats: [], streamer: false },
      }),
    ).send(
      Message.ClickedPlayAudio({
        track: {
          chatId: 'a:1',
          messageId: '11534336',
          fileId: 11,
          mime: 'audio/ogg',
          duration: 4,
          kind: 'voice',
          title: 'Ann',
        },
      }),
    )
    expect(pendingArgs(s, 'OpenContent')).toEqual([])
    expect(lineIn(s.model, 'a:1', '11534336')?.media?.listened).toBeUndefined()
    s.resolve(LoadFile, Message.LoadedFile({ key: 'a:11', url: 'blob:11' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

const roundLine = (id: string) =>
  line(id, '', {
    media: {
      kind: 'videoNote',
      fileId: 21,
      width: 240,
      height: 240,
      duration: 5,
      name: '',
      mime: 'video/mp4',
      size: 1,
      caption: '',
      secret: false,
      spoiler: false,
    },
  })

const roundChat = (ghost: boolean): Model =>
  UiStruct.evolve(openAnn, {
    faces: [
      face('a:1', {
        order: '10',
        history: 'Loaded',
        lines: [roundLine('22020096')],
      }),
    ],
    settings: { ghost, ghostChats: [], streamer: false },
  })

test('a round video watched full screen counts as played, except in ghost mode', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(roundChat(false)).send(
      Message.ClickedRoundFullscreen({ chatId: 'a:1', messageId: '22020096' }),
    )
    expect(pendingArgs(s, 'OpenContent')).toEqual([
      { accountId: 'a', chatId: 'a:1', messageId: '22020096' },
    ])
    expect(lineIn(s.model, 'a:1', '22020096')?.media?.listened).toBe(true)
    s.resolve(OpenContent, quiet).resolve(
      LoadFile,
      Message.LoadedFile({ key: 'a:21', url: 'blob:21' }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(roundChat(true)).send(
      Message.ClickedRoundFullscreen({ chatId: 'a:1', messageId: '22020096' }),
    )
    expect(pendingArgs(s, 'OpenContent')).toEqual([])
    expect(lineIn(s.model, 'a:1', '22020096')?.media?.listened).toBeUndefined()
    s.resolve(LoadFile, Message.LoadedFile({ key: 'a:21', url: 'blob:21' }))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a tap on a round video whose download failed tries it again', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const track = {
      chatId: 'a:1',
      messageId: '22020096',
      fileId: 21,
      mime: 'video/mp4',
      duration: 5,
      kind: 'videoNote' as const,
      title: 'Ann',
    }
    s.given(
      UiStruct.evolve(roundChat(true), { files: { 'a:21': 'failed' } }),
    ).send(Message.TappedRoundVideo({ track }))
    expect(pendingArgs(s, 'LoadFile')).toEqual([
      { accountId: 'a', fileId: 21, mime: 'video/mp4', key: 'a:21' },
    ])
    expect(s.model.files['a:21']).toBe('')
    s.resolve(LoadFile, Message.LoadedFile({ key: 'a:21', url: 'blob:21' }))
    expect(s.model.files['a:21']).toBe('blob:21')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a round video full screen goes on from its circle, its controls under it', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const track = {
      chatId: 'a:1',
      messageId: '22020096',
      fileId: 21,
      mime: 'video/mp4',
      duration: 5,
      kind: 'videoNote' as const,
      title: 'Ann',
    }
    s.given(
      UiStruct.evolve(roundChat(false), {
        files: { 'a:21': 'blob:21' },
        viewer: Option.some({ chatId: 'a:1', messageId: '22020096' }),
        roundVideo: Option.some({
          track,
          playing: true,
          time: 2,
          duration: 5,
          seekAt: 0,
          seekNonce: 0,
        }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '22020096' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      // The thread's circle shows its still while the viewer has it: one
      // copy plays, from where the player is.
      .expectMount(
        PlayRoundVideo({
          src: '',
          playing: true,
          seekAt: 0,
          seekNonce: 0,
          rate: 1,
          startAt: 2,
        }),
      )
      .expectMount(
        PlayRoundVideo({
          src: 'blob:21',
          playing: true,
          seekAt: 0,
          seekNonce: 0,
          rate: 1,
          startAt: 2,
        }),
      )
      // Play, pause and seeking sit under the circle, out of its clip.
      .expect(HtmlLocator.role('group', { name: 'Video message controls' }))
      .toHaveText(/0:02 \/ 0:05/)
      .click(
        Locator.inside(
          HtmlLocator.role('group', { name: 'Video message controls' }),
          HtmlLocator.role('button', { name: 'Pause' }),
        ),
      )
      .expect(
        Locator.inside(
          HtmlLocator.role('group', { name: 'Video message controls' }),
          HtmlLocator.role('button', { name: 'Play' }),
        ),
      )
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('leaving the chat stops its round video', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(roundChat(false), {
        roundVideo: Option.some({
          track: {
            chatId: 'a:1',
            messageId: '22020096',
            fileId: 21,
            mime: 'video/mp4',
            duration: 5,
            kind: 'videoNote' as const,
          },
          playing: true,
          time: 1,
          duration: 5,
          seekAt: 0,
          seekNonce: 0,
        }),
      }),
    ).send(Message.ClickedBack())
    expect(Option.isNone(s.model.roundVideo)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('in ghost mode the secret media pill does not open it in Telegram', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(roundChat(true)).send(
      Message.ClickedOpenSecret({ chatId: 'a:1', messageId: '22020096' }),
    )
    expect(pendingArgs(s, 'OpenSecret')).toEqual([])
    expect(s.model.notice).toMatch(/Ghost mode is on/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test("Esc closes a message's menu, and never the open chat itself", () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(openAnn, {
        messageMenu: Option.some({
          chatId: 'a:1',
          messageId: '1048576',
          x: 10,
          y: 10,
          actions: Option.none(),
        }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('button', { name: 'Close menu' }))
      .toExist()
      .fireDocument('keydown', { key: 'Escape' })
      .expect(HtmlLocator.role('button', { name: 'Close menu' }))
      .toBeAbsent()
      // Nothing open on top: Esc does nothing, and the chat stays open.
      .fireDocument('keydown', { key: 'Escape' })
      .expectIgnored()
      .expect(HtmlLocator.role('textbox', { name: 'Message' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Esc closes an open profile', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(openAnn, {
        profile: Option.some({
          chatId: 'a:1',
          tab: 'media' as const,
          counts: {},
          topics: [],
          items: [],
          status: 'Loaded' as const,
        }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('complementary', { name: 'Profile' }))
      .toExist()
      .fireDocument('keydown', { key: 'Escape' })
      .expect(HtmlLocator.role('complementary', { name: 'Profile' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('messages this account sent show a spinner, a check, then two', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(openAnn, {
        faces: [
          face('a:1', {
            order: '10',
            history: 'Loaded',
            readOutbox: '2097152',
            lines: [
              line('2097152', 'read one', { mine: true }),
              line('3145728', 'sent one', { mine: true }),
              line('3145729', 'on its way', { mine: true, sending: true }),
            ],
          }),
        ],
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '2097152' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('img', { name: 'Read' }))
      .toHaveCount(1)
      .expect(HtmlLocator.role('img', { name: 'Sent' }))
      .toHaveCount(1)
      // In its bubble and in the chat's row.
      .expect(HtmlLocator.role('img', { name: 'Sending' }))
      .toHaveCount(2)
  }).pipe(Effect.scoped, Effect.runSync)
})

test("the player bar shows what plays, as Telegram's", () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(voices, {
        audio: Option.some({
          track: {
            chatId: 'a:1',
            messageId: '14680064',
            fileId: 14,
            mime: 'audio/ogg',
            duration: 4,
            kind: 'voice' as const,
            title: 'Ann',
          },
          playing: true,
          time: 1,
          duration: 4,
          seekAt: 0,
          seekNonce: 0,
        }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '11534336' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expectMount(
        NowPlaying({
          title: 'Voice message',
          artist: 'Ann',
          cover: '',
          playing: true,
          time: 1,
          duration: 4,
          rate: 1,
          previous: true,
          next: false,
        }),
      )
      .expectMount(
        PlayAudio({
          src: '',
          playing: true,
          seekAt: 0,
          seekNonce: 0,
          rate: 1,
        }),
      )
      .expect(HtmlLocator.role('region', { name: 'Player' }))
      .toHaveText(/Ann/)
      .expect(HtmlLocator.role('region', { name: 'Player' }))
      .toHaveText(/Voice message · 0:01 \/ 0:04/)
      .expect(HtmlLocator.role('button', { name: 'Pause' }))
      .toExist()
      // Voice messages are before it; nothing is after.
      .expect(HtmlLocator.role('button', { name: 'Previous track' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Next track' }))
      .toBeDisabled()
      // Its line seeks where it is dragged, a finger on a phone too.
      .type(
        Locator.inside(
          HtmlLocator.role('region', { name: 'Player' }),
          HtmlLocator.role('slider', { name: 'Seek' }),
        ),
        '500',
      )
      .expectMount(
        PlayAudio({ src: '', playing: true, seekAt: 2, seekNonce: 1, rate: 1 }),
      )
      .expect(HtmlLocator.role('region', { name: 'Player' }))
      .toHaveText(/0:02 \/ 0:04/)
      .click(HtmlLocator.role('button', { name: 'Close player' }))
      .expect(HtmlLocator.role('region', { name: 'Player' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

const photoLine = (id: string): ChatLine =>
  line(id, '', {
    media: {
      kind: 'photo',
      fileId: Number(id.slice(0, 2)),
      width: 800,
      height: 600,
      duration: 0,
      name: '',
      mime: 'image/jpeg',
      size: 1,
      caption: '',
      secret: false,
      spoiler: false,
    },
  })

test('a GIF in the profile shows its still, or its first frame where it has none', () => {
  Effect.gen(function* () {
    const gif = (id: string, fileId: number, thumbFileId?: number) => {
      const line = photoLine(id)
      return {
        ...line,
        media: {
          ...line.media!,
          kind: 'animation' as const,
          mime: 'video/mp4',
          fileId,
          ...(thumbFileId === undefined ? {} : { thumbFileId }),
        },
      }
    }
    const story = yield* Story.make(App, {})
    const opened = UiStruct.evolve(openAnn, {
      profile: Option.some({
        chatId: 'a:1',
        tab: 'gifs' as const,
        counts: { gifs: 2 },
        topics: [],
        items: [],
        status: 'Loading' as const,
      }),
    })
    const loaded = Message.LoadedSharedMedia({
      chatId: 'a:1',
      tab: 'gifs',
      lines: [gif('3', 41, 42), gif('2', 43)],
      more: false,
    })
    story.given(opened).send(loaded)
    expect(pendingArgs(story, 'LoadFile').map(({ fileId }) => fileId)).toEqual([
      41, 43, 42,
    ])
    for (const id of [41, 43, 42]) {
      story.resolve(
        LoadFile,
        Message.LoadedFile({ key: `a:${id}`, url: `blob:${id}` }),
      )
    }
    const s = yield* HtmlScene.make(App, {})
    s.given(story.model)
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(Locator.attr('src', 'blob:42'))
      .toExist()
      .expect(Locator.attr('src', 'blob:43'))
      .toExist()
      .expect(Locator.attr('src', 'blob:41'))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test("a chat's avatar opens its profile, with its shared media by tab", () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(openAnn)
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .click(HtmlLocator.role('button', { name: 'Chat info' }))
    expect(pendingArgs(s, 'LoadSharedMedia')).toEqual([
      { accountId: 'a', chatId: 'a:1', tab: 'media' },
    ])
    expect(pendingArgs(s, 'LoadChatProfile')).toEqual([
      { accountId: 'a', chatId: 'a:1' },
    ])
    s.resolve(
      LoadSharedMedia,
      Message.LoadedSharedMedia({
        chatId: 'a:1',
        tab: 'media',
        lines: [photoLine('31457280')],
        more: false,
      }),
    )
      .resolve(LoadFile, Message.LoadedFile({ key: 'a:31', url: 'blob:31' }))
      .resolve(
        LoadSharedCounts,
        Message.LoadedSharedCounts({
          chatId: 'a:1',
          counts: { media: 1, files: 0, links: 2, music: 0, voice: 0, gifs: 0 },
        }),
      )
      .resolve(
        LoadChatProfile,
        Message.LoadedChatProfile({
          chatId: 'a:1',
          info: { username: 'ann', phone: '123', bio: 'Hello', members: 0 },
        }),
      )
      .resolve(LeavePlace, quiet)
      // Telegram knows people: the profile asks who the chat is with.
      .resolve(LoadPersonOfChat, Message.CompletedQuietly())
      .expect(HtmlLocator.role('complementary', { name: 'Profile' }))
      .toHaveText(/@ann/)
      // Tabs Telegram counts nothing in are left out.
      .expect(HtmlLocator.role('tab', { name: 'Links' }))
      .toExist()
      .expect(HtmlLocator.role('tab', { name: 'Music' }))
      .toBeAbsent()
      .click(HtmlLocator.role('button', { name: 'Photo' }))
      .expectMount(ZoomPhoto({ id: '31457280' }))
      .expect(HtmlLocator.role('dialog', { name: 'Media viewer' }))
      .toExist()
    s.fireCustomEvent(BACK_EVENT)
      .expect(HtmlLocator.role('dialog', { name: 'Media viewer' }))
      .toBeAbsent()
      .fireCustomEvent(BACK_EVENT)
      .expect(HtmlLocator.role('complementary', { name: 'Profile' }))
      .toBeAbsent()
      .resolve(ReturnToPlace, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Show in chat goes from the profile and its viewer to the message', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const photo = photoLine('31457280')
    s.given(
      UiStruct.evolve(openAnn, {
        profile: Option.some({
          chatId: 'a:1',
          tab: 'media' as const,
          counts: { media: 1 },
          topics: [],
          items: [photo],
          status: 'Loaded' as const,
        }),
        viewer: Option.some({
          chatId: 'a:1',
          messageId: '31457280',
          profile: true,
        }),
      }),
    ).send(
      Message.ClickedFoundMessage({ chatId: 'a:1', messageId: '31457280' }),
    )
    // Both covered the chat on a phone: they close, and the thread loads
    // around the message (not in it yet).
    expect(Option.isNone(s.model.viewer)).toBe(true)
    expect(Option.isNone(s.model.profile)).toBe(true)
    expect(pendingArgs(s, 'LoadAround')).toEqual([
      { accountId: 'a', chatId: 'a:1', messageId: '31457280' },
    ])
    s.resolve(
      LoadAround,
      Message.FailedAround({ id: 'a:1', messageId: '31457280' }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a quoted message is looked for page by page where the history cannot open at it', () => {
  const discord: Model = UiStruct.evolve(openAnn, {
    accounts: [{ ...account, network: 'discord' }],
    faces: faces =>
      faces.map(item =>
        item.id === 'a:1' ? { ...item, oldestId: '1048576' } : item,
      ),
  })
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(discord)
      .send(Message.ClickedQuote({ chatId: 'a:1', messageId: 'first' }))
      .resolve(
        LoadAround,
        Message.FailedAround({ id: 'a:1', messageId: 'first' }),
      )
    expect(pendingArgs(s, 'LoadHistory')).toEqual([
      { accountId: 'a', chatId: 'a:1', before: '1048576' },
    ])
    s.resolve(
      LoadHistory,
      Message.LoadedHistory({
        id: 'a:1',
        older: true,
        before: '1048576',
        oldestId: 'middle',
        complete: false,
        lines: [line('middle', 'Between')],
      }),
    )
    expect(pendingArgs(s, 'LoadHistory')).toEqual([
      { accountId: 'a', chatId: 'a:1', before: 'middle' },
    ])
    s.resolve(
      LoadHistory,
      Message.LoadedHistory({
        id: 'a:1',
        older: true,
        before: 'middle',
        oldestId: 'first',
        complete: false,
        lines: [line('first', 'The first word')],
      }),
    )
    expect(pendingArgs(s, 'LoadHistory')).toEqual([])
    expect(Option.getOrUndefined(s.model.jump)).toMatchObject({
      chatId: 'a:1',
      messageId: 'first',
    })
    expect(s.model.error).toBe('')

    // One that is nowhere is said not to be there, and the thread stays.
    s.send(Message.ClickedQuote({ chatId: 'a:1', messageId: 'gone' }))
      .resolve(
        LoadAround,
        Message.FailedAround({ id: 'a:1', messageId: 'gone' }),
      )
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: 'a:1',
          older: true,
          before: 'first',
          complete: true,
          lines: [],
        }),
      )
    expect(s.model.error).toBe('That message could not be found in this chat.')
    expect(Option.isNone(s.model.seeking)).toBe(true)
    expect(s.model.faces.find(item => item.id === 'a:1')?.lines).toHaveLength(4)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a message found opens in a chat not opened before, where the history cannot open at it', () => {
  const instagram: Model = UiStruct.evolve(openAnn, {
    accounts: [{ ...account, network: 'instagram' }],
    maybeOpenChatId: Option.none(),
    faces: faces =>
      faces.map(item =>
        item.id === 'a:1' ? { ...item, lines: [], history: undefined } : item,
      ),
  })
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(instagram)
      .send(Message.ClickedFoundMessage({ chatId: 'a:1', messageId: 'first' }))
      .resolve(
        LoadAround,
        Message.FailedAround({ id: 'a:1', messageId: 'first' }),
      )
    // Nothing else was asked for: its newest page is now.
    expect(pendingArgs(s, 'LoadHistory')).toEqual([
      { accountId: 'a', chatId: 'a:1' },
    ])
    s.resolve(
      LoadHistory,
      Message.LoadedHistory({
        id: 'a:1',
        complete: true,
        lines: [line('first', 'The first word'), line('second', 'Another')],
      }),
    )
    expect(Option.getOrUndefined(s.model.jump)).toMatchObject({
      chatId: 'a:1',
      messageId: 'first',
    })
    expect(Option.isNone(s.model.seeking)).toBe(true)
    s.resolve(LoadPresence, Message.CompletedQuietly()).resolve(
      MarkRead,
      Message.CompletedQuietly(),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Saved Messages lists the chats it has messages from, each a filter', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        accounts: [
          {
            ...account,
            chats: [
              ...account.chats,
              { id: 'a:9', title: 'Saved Messages', kind: 'Saved' },
            ],
          },
        ],
      }),
    ).send(Message.ClickedChatInfo({ chatId: 'a:9' }))
    expect(Option.getOrUndefined(s.model.profile)?.tab).toBe('chats')
    expect(pendingArgs(s, 'LoadSavedTopics')).toEqual([{ accountId: 'a' }])
    expect(pendingArgs(s, 'LoadChatProfile')).toEqual([])
    s.resolve(
      LoadSavedTopics,
      Message.LoadedSavedTopics({
        topics: [
          {
            id: '77',
            title: 'Ann',
            kind: 'chat',
            text: 'hi',
            date: 1,
            pinned: false,
            order: '5',
          },
        ],
      }),
    )
      .resolve(LoadSharedCounts, quiet)
      .resolve(LeavePlace, quiet)
      .send(Message.ClickedSavedTopic({ topic: '77' }))
    // The messages saved from Ann, and every tab, counted for her.
    expect(pendingArgs(s, 'LoadSharedMedia')).toEqual([
      { accountId: 'a', chatId: 'a:9', tab: 'messages', topic: '77' },
    ])
    expect(pendingArgs(s, 'LoadSharedCounts')).toEqual([
      { accountId: 'a', chatId: 'a:9', topic: '77' },
    ])
    s.resolve(
      LoadSharedMedia,
      Message.LoadedSharedMedia({
        chatId: 'a:9',
        tab: 'messages',
        topic: '77',
        lines: [line('41943040', 'saved from Ann')],
        more: false,
      }),
    )
      .resolve(LoadSharedCounts, quiet)
      .send(Message.ClickedSavedTopic({}))
    expect(Option.getOrUndefined(s.model.profile)).toMatchObject({
      tab: 'chats',
    })
    expect(Option.getOrUndefined(s.model.profile)?.topic).toBeUndefined()
    s.resolve(
      LoadSavedTopics,
      Message.LoadedSavedTopics({ topics: [] }),
    ).resolve(LoadSharedCounts, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the media viewer opens over a chat, and Escape closes it', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const photo = line('1048576', '', {
      media: {
        kind: 'photo',
        fileId: 5,
        width: 800,
        height: 600,
        duration: 0,
        name: '',
        mime: 'image/jpeg',
        size: 1,
        caption: '',
        secret: false,
        spoiler: false,
      },
    })
    s.given(
      UiStruct.evolve(openAnn, {
        faces: [
          face('a:1', { order: '10', history: 'Loaded', lines: [photo] }),
        ],
        viewer: Option.some({ chatId: 'a:1', messageId: '1048576' }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      // A photo zooms in the viewer, not the page.
      .expectMount(ZoomPhoto({ id: '1048576' }))
    // Every keyboard shortcut is in one Subscription: two sharing a key
    // fail the page, which went blank when the viewer opened.
    expect(
      s.subscriptions.filter(key => key.endsWith('"keydown"')),
    ).toHaveLength(1)
    s.expect(HtmlLocator.role('dialog', { name: 'Media viewer' }))
      .toExist()
      .fireDocument('keydown', { key: 'Escape' })
      .expect(HtmlLocator.role('dialog', { name: 'Media viewer' }))
      .toBeAbsent()
    expect(
      s.subscriptions.filter(key => key.endsWith('"keydown"')),
    ).toHaveLength(1)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Telegram folders are tabs with their chats and unread counts', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        folders: { a: [{ id: 3, title: 'Work', icon: 'Work' }] },
        faces: [
          face('a:1', { order: '10' }),
          face('a:2', { order: '20', folders: [3], unread: 2 }),
          face('a:3', { order: '5', archived: true, folders: [3] }),
        ],
      }),
    )
      .expect(HtmlLocator.role('tab', { name: 'Work' }))
      .toExist()
      .expect(HtmlLocator.role('tab', { name: 'Groups' }))
      .toBeAbsent()
      .click(HtmlLocator.role('tab', { name: 'Work' }))
      // A folder holds its chats, archived ones too.
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(2)
      .fireDocument('keydown', { key: '1', ctrl: true })
      .expect(HtmlLocator.role('tab', { name: 'All' }))
      .toHaveAttribute('aria-selected', 'true')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a pinned message shows in its bar and can be unpinned', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn).send(
      Message.ClickedPinMessage({
        chatId: 'a:1',
        messageId: '1048576',
        pinned: true,
      }),
    )
    expect(pendingArgs(s, 'SetMessagePinned')).toEqual([
      { accountId: 'a', chatId: 'a:1', messageId: '1048576', pinned: true },
    ])
    s.resolve(SetMessagePinned, Message.ChangedPin({ chatId: 'a:1' })).resolve(
      LoadPins,
      Message.LoadedPins({ chatId: 'a:1', lines: [] }),
    )
    expect(s.model.pinnedBar['a:1']?.text).toBe('Hello there')
    expect(
      s.model.faces.find(item => item.id === 'a:1')?.lines[0]?.pinned,
    ).toBe(true)
    s.send(
      Message.ClickedPinMessage({
        chatId: 'a:1',
        messageId: '1048576',
        pinned: false,
      }),
    )
      .resolve(SetMessagePinned, Message.ChangedPin({ chatId: 'a:1' }))
      .resolve(LoadPins, Message.LoadedPins({ chatId: 'a:1', lines: [] }))
    expect(s.model.pinnedBar['a:1']).toBeUndefined()
    // Pinned elsewhere: a message this page has goes in the bar at once.
    s.send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.Pinned({
            chatId: 'a:1',
            messageId: '2097152',
            pinned: true,
          }),
        ],
      }),
    )
    expect(s.model.pinnedBar['a:1']?.id).toBe('2097152')
    s.resolve(LoadPins, Message.LoadedPins({ chatId: 'a:1', lines: [] }))
    // Unpinned elsewhere: the bar asks Telegram which is pinned now.
    s.send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.Pinned({
            chatId: 'a:1',
            messageId: '2097152',
            pinned: false,
          }),
        ],
      }),
    )
      .resolve(LoadPinned, Message.LoadedPinned({ chatId: 'a:1' }))
      .resolve(LoadPins, Message.LoadedPins({ chatId: 'a:1', lines: [] }))
    expect(s.model.pinnedBar['a:1']).toBeUndefined()
  }).pipe(Effect.scoped, Effect.runSync)
})

/** The short notice at the bottom of the page. */
const notice = (text: string) =>
  Locator.and(HtmlLocator.role('status'), Locator.text(text, { exact: true }))

/** Ann's chat open, with Telegram's leave to delete it for her too. */
const annDeletable: Model = UiStruct.evolve(openAnn, {
  faces: openAnn.faces.map(item =>
    item.id === 'a:1' ? { ...item, canDeleteForAll: true } : item,
  ),
})

test('Delete chat asks first; the chat leaves the list once Telegram deleted it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(annDeletable)
      .send(Message.ClickedHeaderMenu())
      .send(Message.ClickedDeleteChat())
    expect(s.model.deletingChat).toEqual(
      Option.some({ chatId: 'a:1', revoke: false }),
    )
    expect(s.model.headerMenuOpen).toBe(false)
    // "Also delete for Ann".
    s.send(Message.ToggledDeleteChatForAll()).send(
      Message.ConfirmedDeleteChat(),
    )
    expect(pendingArgs(s, 'DeleteChat')).toEqual([
      { accountId: 'a', chatId: 'a:1', revoke: true },
    ])
    // Listed and open until Telegram answers.
    expect(s.model.accounts[0]?.chats.map(chat => chat.id)).toContain('a:1')
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('a:1')
    s.resolve(
      DeleteChat,
      Message.DeletedChat({ accountId: 'a', chatId: 'a:1' }),
    )
    expect(s.model.accounts[0]?.chats.map(chat => chat.id)).toEqual([
      'a:2',
      'a:3',
    ])
    expect(Option.isNone(s.model.maybeOpenChatId)).toBe(true)
    // Telegram's next preview of it, in no list now, does not bring it back.
    s.send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.Preview({
            face: face('a:1', { title: 'Ann', kind: 'Dialog', order: '0' }),
          }),
        ],
      }),
    )
    expect(s.model.accounts[0]?.chats.map(chat => chat.id)).toEqual([
      'a:2',
      'a:3',
    ])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a chat Telegram would not delete stays, with a notice', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn)
      .send(Message.ClickedDeleteChat())
      .send(Message.ConfirmedDeleteChat())
    // Without Telegram's leave the box is not offered, so never for both.
    expect(pendingArgs(s, 'DeleteChat')).toEqual([
      { accountId: 'a', chatId: 'a:1', revoke: false },
    ])
    s.resolve(
      DeleteChat,
      Message.FailedDeleteChat({
        error: 'Could not delete the chat: REQUEST_FAILED',
      }),
    )
    expect(s.model.notice).toBe('Could not delete the chat: REQUEST_FAILED')
    expect(s.model.accounts[0]?.chats.map(chat => chat.id)).toContain('a:1')
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('a:1')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a group is left from its menu, as Telegram does', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        maybeOpenChatId: Option.some('a:2'),
        faces: [
          face('a:1', { order: '10' }),
          face('a:2', { order: '20', history: 'Loaded' }),
          face('a:3', { order: '5', archived: true }),
        ],
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .click(HtmlLocator.role('button', { name: 'Leave group' }))
      .expect(HtmlLocator.role('dialog', { name: 'Leave group' }))
      .toHaveText(/Are you sure you want to leave Team\?/)
      .expect(HtmlLocator.role('checkbox'))
      .toBeAbsent()
      .click(HtmlLocator.role('button', { name: 'Leave group' }))
    expect(pendingArgs(s, 'DeleteChat')).toEqual([
      { accountId: 'a', chatId: 'a:2', revoke: false },
    ])
    s.resolve(
      DeleteChat,
      Message.DeletedChat({ accountId: 'a', chatId: 'a:2' }),
    )
      .expect(HtmlLocator.role('listitem'))
      .toHaveCount(1)
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Select a chat/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('leaving from a topic leaves the group it is in, by its name', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(signedIn, {
        maybeOpenChatId: Option.some(topicThreadId('a:2', 5)),
      }),
    ).send(Message.ClickedDeleteChat())
    expect(s.model.deletingChat).toEqual(
      Option.some({ chatId: 'a:2', revoke: false }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test("auto-delete shows the chat's timer from Telegram and sets another", () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(openAnn, {
        faces: [
          face('a:1', { order: '10', history: 'Loaded', autoDelete: 86_400 }),
          face('a:2', { order: '20' }),
          face('a:3', { order: '5', archived: true }),
        ],
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .expect(HtmlLocator.role('button', { name: 'Auto-delete' }))
      .toHaveText(/1 day/)
      .click(HtmlLocator.role('button', { name: 'Auto-delete' }))
      .expect(HtmlLocator.role('menuitemradio', { name: '1 day' }))
      .toHaveAttribute('aria-checked', 'true')
      .expect(HtmlLocator.role('menuitemradio'))
      .toHaveCount(4)
      .click(HtmlLocator.role('menuitemradio', { name: '1 week' }))
    expect(pendingArgs(s, 'SetAutoDelete')).toEqual([
      { accountId: 'a', chatId: 'a:1', seconds: 604_800, before: 86_400 },
    ])
    // Telegram refused: the day comes back, and a notice says why.
    s.resolve(
      SetAutoDelete,
      Message.FailedAutoDelete({
        chatId: 'a:1',
        seconds: 86_400,
        error: 'Could not change auto-delete: CHAT_ADMIN_REQUIRED',
      }),
    )
      .expect(notice('Could not change auto-delete: CHAT_ADMIN_REQUIRED'))
      .toExist()
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .expect(HtmlLocator.role('button', { name: 'Auto-delete' }))
      .toHaveText(/1 day/)
      .click(HtmlLocator.role('button', { name: 'Auto-delete' }))
      .click(HtmlLocator.role('menuitemradio', { name: 'Off' }))
    expect(pendingArgs(s, 'SetAutoDelete')).toEqual([
      { accountId: 'a', chatId: 'a:1', seconds: 0, before: 86_400 },
    ])
    s.resolve(SetAutoDelete, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a chat renamed on another device has its new name', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const renamed = (title: string) =>
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.Preview({
            face: face('a:1', { order: '10', title, kind: 'Dialog' }),
          }),
        ],
      })
    const titles = () =>
      s.model.accounts
        .flatMap(item => item.chats)
        .filter(chat => chat.id === 'a:1')
        .map(chat => chat.title)
    s.given(openAnn).send(renamed('Ann at work'))
    expect(titles()).toEqual(['Ann at work'])
    // A row that comes without a name takes none away.
    s.send(renamed(''))
    expect(titles()).toEqual(['Ann at work'])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('an auto-delete timer set on another device shows in the menu', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn).send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.Preview({
            face: face('a:1', { order: '10', autoDelete: 2_678_400 }),
          }),
        ],
      }),
    )
    expect(s.model.faces.find(item => item.id === 'a:1')?.autoDelete).toBe(
      2_678_400,
    )
    // The same timer again asks Telegram nothing.
    s.send(Message.ClickedAutoDeleteChoice({ seconds: 2_678_400 }))
    expect(pendingArgs(s, 'SetAutoDelete')).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

const work = {
  id: 'b',
  title: 'Work',
  network: 'telegram',
  chats: [{ id: 'b:1', title: 'Boss', kind: 'Dialog' }],
} satisfies typeof import('./telegram').Account.Type

test('Log out asks first, then the page shows the other account', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(openAnn, {
        accounts: [account, work],
        connection: { a: 'Ready', b: 'Ready' },
        faces: [...openAnn.faces, face('b:1', { order: '1' })],
      }),
    )
      .send(Message.ClickedMenu())
      .send(Message.ClickedLogOut({ accountId: 'a' }))
    expect(s.model.loggingOut).toEqual(
      Option.some({ accountId: 'a', busy: false }),
    )
    expect(s.model.menuOpen).toBe(false)
    s.send(Message.ConfirmedLogOut())
    expect(pendingArgs(s, 'LogOut')).toEqual([{ accountId: 'a' }])
    // Back leaves the dialog while Telegram logs out.
    s.keepPending(LogOut).send(Message.ClosedLogOutDialog())
    expect(Option.getOrUndefined(s.model.loggingOut)?.busy).toBe(true)
    s.resolve(LogOut, Message.LoggedOut({ accountId: 'a' }))
    expect(s.model.accounts.map(item => item.id)).toEqual(['b'])
    expect(s.model.selectedAccountId).toBe('b')
    expect(Option.isNone(s.model.maybeOpenChatId)).toBe(true)
    expect(Option.isNone(s.model.loggingOut)).toBe(true)
    expect(s.model.faces.map(item => item.id)).toEqual(['b:1'])
    expect(s.model.connection).toEqual({ b: 'Ready' })
  }).pipe(Effect.scoped, Effect.runSync)
})

test('logging out the last account shows the login card with a QR code', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn)
      .send(Message.ClickedLogOut({ accountId: 'a' }))
      .send(Message.ConfirmedLogOut())
      .resolve(LogOut, Message.LoggedOut({ accountId: 'a' }))
    expect(s.model.accounts).toEqual([])
    expect(s.model.selectedAccountId).toBe('')
    expect(s.model.login).toEqual({ _tag: 'Editing' })
    expect(pendingArgs(s, 'BeginLogin').map(args => args.qr)).toEqual([true])
    s.resolve(
      BeginLogin,
      Message.FailedAuthenticate({ error: 'offline', sourceId: '' }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Log out is under Accounts, and a refused log out keeps the account', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(signedIn)
      .click(HtmlLocator.role('button', { name: 'Menu' }))
      .click(HtmlLocator.role('button', { name: 'Accounts' }))
      .click(HtmlLocator.role('button', { name: 'Settings of Me' }))
      .click(HtmlLocator.role('button', { name: 'Log out of Me' }))
      .expect(HtmlLocator.role('dialog', { name: 'Log out' }))
      .toHaveText(/Are you sure you want to log out of Me\?/)
      .click(HtmlLocator.role('button', { name: 'Log out' }))
      .expect(HtmlLocator.role('button', { name: 'Logging out…' }))
      .toBeDisabled()
      .resolve(
        LogOut,
        Message.FailedLogOut({
          error: 'Could not log out: Telegram did not answer in time',
        }),
      )
      .expect(HtmlLocator.role('dialog', { name: 'Log out' }))
      .toBeAbsent()
      .expect(notice('Could not log out: Telegram did not answer in time'))
      .toExist()
      // Still there, on the account's page.
      .expect(HtmlLocator.role('button', { name: 'Log out of Me' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

/** Ann's chat open on later messages: its first one is not loaded. */
const annLater: Model = UiStruct.evolve(openAnn, {
  faces: openAnn.faces.map(item =>
    item.id === 'a:1'
      ? {
          ...item,
          lines: [line('5242880', 'Later'), line('6291456', 'Latest')],
          oldestId: '5242880',
          older: 'Idle' as const,
        }
      : item,
  ),
})

test('Go to first message loads the whole history, then shows the first message', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(annLater)
      .send(Message.ClickedHeaderMenu())
      .send(Message.ClickedFirstMessage())
    expect(s.model.headerMenuOpen).toBe(false)
    expect(pendingArgs(s, 'FirstMessage')).toEqual([
      { accountId: 'a', chatId: 'a:1' },
    ])
    // No popup until it takes a while.
    expect(Option.getOrUndefined(s.model.firstLoad)?.shown).toBe(false)
    s.keepPending(FirstMessage)
      .send(
        Message.ReceivedLive({
          accountId: 'a',
          events: [
            LiveEvent.HistoryProgress({
              chatId: 'a:1',
              loaded: 300,
              total: 1200,
              wait: 0,
            }),
          ],
        }),
      )
      .send(Message.RevealedFirstLoad({ chatId: 'a:1' }))
    expect(s.model.firstLoad).toEqual(
      Option.some({
        accountId: 'a',
        chatId: 'a:1',
        loaded: 300,
        total: 1200,
        wait: 0,
        shown: true,
      }),
    )
    // Back is the popup's Cancel while it shows.
    expect(backMessage(s.model)).toEqual(
      Option.some(Message.ClickedCancelFirstLoad()),
    )
    s.resolve(
      FirstMessage,
      Message.FoundFirstMessage({ chatId: 'a:1', messageId: '1048576' }),
    )
    expect(Option.isNone(s.model.firstLoad)).toBe(true)
    expect(pendingArgs(s, 'LoadStart')).toEqual([
      { accountId: 'a', chatId: 'a:1', messageId: '1048576' },
    ])
    s.resolve(
      LoadStart,
      Message.LoadedAround({
        id: 'a:1',
        messageId: '1048576',
        lines: [line('1048576', 'The very first'), line('2097152', 'Next')],
        oldestId: '1048576',
        newest: false,
        start: true,
      }),
    ).resolve(MarkRead, quiet)
    const ann = s.model.faces.find(item => item.id === 'a:1')
    // Nothing older to page to; newer pages come as the thread scrolls.
    expect(ann?.older).toBe('Complete')
    expect(ann?.newer).toBe('Idle')
    expect(ann?.lines[0]?.text).toBe('The very first')
    expect(Option.getOrUndefined(s.model.jump)?.messageId).toBe('1048576')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a history already on this device goes to its first message without a popup', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn).send(Message.ClickedFirstMessage())
    s.resolve(
      FirstMessage,
      Message.FoundFirstMessage({ chatId: 'a:1', messageId: '1048576' }),
    )
    // The thread has it: no page to load, only the scroll.
    expect(pendingArgs(s, 'LoadStart')).toEqual([])
    expect(Option.getOrUndefined(s.model.jump)?.messageId).toBe('1048576')
    expect(s.model.faces.find(item => item.id === 'a:1')?.older).toBe(
      'Complete',
    )
    expect(Option.isNone(s.model.firstLoad)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Cancel stops loading the history, and a refusal says so', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(annLater)
      .send(Message.ClickedFirstMessage())
      .keepPending(FirstMessage)
      .send(Message.RevealedFirstLoad({ chatId: 'a:1' }))
      .send(Message.ClickedCancelFirstLoad())
    expect(Option.isNone(s.model.firstLoad)).toBe(true)
    expect(pendingArgs(s, 'CancelFirstMessage')).toEqual([
      { accountId: 'a', chatId: 'a:1' },
    ])
    s.resolve(CancelFirstMessage, quiet).resolve(
      FirstMessage,
      Message.FailedFirstMessage({ chatId: 'a:1', error: 'CANCELLED' }),
    )
    // Already let go: no notice, no jump.
    expect(s.model.notice).toBe('')
    expect(Option.isNone(s.model.jump)).toBe(true)
    s.send(Message.ClickedFirstMessage()).resolve(
      FirstMessage,
      Message.FailedFirstMessage({ chatId: 'a:1', error: 'CHANNEL_PRIVATE' }),
    )
    expect(s.model.notice).toBe('Could not load the messages: CHANNEL_PRIVATE')
    expect(Option.isNone(s.model.firstLoad)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test("Go to first message in another chat stops the first chat's load", () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(openAnn, {
        firstLoad: Option.some({
          accountId: 'a',
          chatId: 'a:2',
          loaded: 10,
          total: 500,
          wait: 0,
          shown: true,
        }),
      }),
    ).send(Message.ClickedFirstMessage())
    expect(pendingArgs(s, 'CancelFirstMessage')).toEqual([
      { accountId: 'a', chatId: 'a:2' },
    ])
    expect(pendingArgs(s, 'FirstMessage')).toEqual([
      { accountId: 'a', chatId: 'a:1' },
    ])
    expect(Option.getOrUndefined(s.model.firstLoad)?.chatId).toBe('a:1')
    s.resolve(CancelFirstMessage, quiet).resolve(
      FirstMessage,
      Message.FoundFirstMessage({ chatId: 'a:1', messageId: '1048576' }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test("the chat's menu has Go to first message", () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(annLater)
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '5242880' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .click(HtmlLocator.role('button', { name: 'Go to first message' }))
    expect(pendingArgs(s, 'FirstMessage')).toEqual([
      { accountId: 'a', chatId: 'a:1' },
    ])
    // Quick: the popup never showed. A chat with no messages stays as is.
    s.expect(HtmlLocator.role('dialog', { name: 'Going to the first message' }))
      .toBeAbsent()
      .resolve(FirstMessage, Message.FoundFirstMessage({ chatId: 'a:1' }))
      .expect(HtmlLocator.role('menu', { name: 'Chat menu' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the popup shows how many messages loaded, of about how many, and cancels', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const popup = HtmlLocator.role('dialog', {
      name: 'Going to the first message',
    })
    s.given(
      UiStruct.evolve(annLater, {
        firstLoad: Option.some({
          accountId: 'a',
          chatId: 'a:1',
          loaded: 300,
          total: 1200,
          wait: 15,
          shown: true,
        }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '5242880' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(popup)
      .toHaveText(/Loading messages… 300 of about 1,200/)
      .expect(popup)
      .toHaveText(/Telegram asked to wait 15 s/)
      .expect(HtmlLocator.role('progressbar', { name: 'Messages loaded' }))
      .toHaveAttribute('aria-valuenow', '300')
      .click(HtmlLocator.role('button', { name: 'Cancel' }))
      .expect(popup)
      .toBeAbsent()
    expect(pendingArgs(s, 'CancelFirstMessage')).toEqual([
      { accountId: 'a', chatId: 'a:1' },
    ])
    s.resolve(CancelFirstMessage, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Settings download every chat in the background, until switched off', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const progress = LiveEvent.Backfill({
      done: 12,
      total: 340,
      current: 'Ann',
      wait: 0,
      finished: false,
    })
    s.given(signedIn).send(Message.ToggledBackgroundDownload())
    expect(pendingArgs(s, 'StoreSettings')).toEqual([
      {
        json: JSON.stringify({
          ghost: false,
          ghostChats: [],
          streamer: false,
          download: true,
        }),
      },
    ])
    // Each signed-in account's client downloads while this runs.
    expect(backgroundDownloads(s.model).map(item => item.key)).toEqual([
      'background-download:"a"',
    ])
    s.resolve(StoreSettings, quiet).send(
      Message.ReceivedLive({ accountId: 'a', events: [progress] }),
    )
    expect(s.model.backfill).toEqual({
      a: { done: 12, total: 340, current: 'Ann', wait: 0, finished: false },
    })
    s.send(Message.ToggledBackgroundDownload())
    expect(pendingArgs(s, 'StoreSettings')).toEqual([
      {
        json: JSON.stringify({
          ghost: false,
          ghostChats: [],
          streamer: false,
          download: false,
        }),
      },
    ])
    expect(backgroundDownloads(s.model)).toEqual([])
    expect(s.model.backfill).toEqual({})
    // A report already on its way does not bring it back.
    s.resolve(StoreSettings, quiet).send(
      Message.ReceivedLive({ accountId: 'a', events: [progress] }),
    )
    expect(s.model.backfill).toEqual({})
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Settings show how far the background download is', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const toggle = HtmlLocator.role('switch', {
      name: 'Download all chats in the background',
    })
    const progress = HtmlLocator.role('status', {
      name: 'Background download',
    })
    const open = UiStruct.evolve(signedIn, {
      settingsOpen: true,
      settingsTab: 'Data',
    })
    const on = (backfill: Model['backfill']) =>
      UiStruct.evolve(open, {
        settings: {
          ghost: false,
          ghostChats: [],
          streamer: false,
          download: true,
        },
        backfill,
      })
    s.given(open)
      .expect(toggle)
      .toHaveAttribute('aria-checked', 'false')
      .expect(progress)
      .toBeAbsent()
      .click(toggle)
      .resolve(StoreSettings, quiet)
      .expect(toggle)
      .toHaveAttribute('aria-checked', 'true')
      .expect(progress)
      .toHaveText('Starting…')
      .given(
        on({
          a: { done: 12, total: 340, current: 'Ann', wait: 0, finished: false },
        }),
      )
      .expect(progress)
      .toHaveText('Downloaded 12 of 340 chats · Ann')
      .given(
        on({
          a: { done: 40, total: 340, current: '', wait: 20, finished: false },
        }),
      )
      .expect(progress)
      .toHaveText(
        'Downloaded 40 of 340 chats · waiting 20 s, as Telegram asked',
      )
      .given(
        on({
          a: { done: 340, total: 340, current: '', wait: 0, finished: true },
        }),
      )
      .expect(progress)
      .toHaveText('All 340 chats downloaded')
  }).pipe(Effect.scoped, Effect.runSync)
})

/** Runs `run` in a page that can record round videos (Chromium's MP4). */
const withVideoRecording = (run: () => void) => {
  vi.stubGlobal('MediaRecorder', {
    isTypeSupported: (type: string) =>
      type === 'video/mp4;codecs=avc1.42E01E,opus',
  })
  const devices = Object.getOwnPropertyDescriptor(navigator, 'mediaDevices')
  Object.defineProperty(navigator, 'mediaDevices', {
    value: { getUserMedia: () => Promise.reject(new Error('test')) },
    configurable: true,
  })
  const capture = Reflect.get(HTMLCanvasElement.prototype, 'captureStream')
  Reflect.set(HTMLCanvasElement.prototype, 'captureStream', () => undefined)
  try {
    run()
  } finally {
    vi.unstubAllGlobals()
    if (devices === undefined) {
      Reflect.deleteProperty(navigator, 'mediaDevices')
    } else {
      Object.defineProperty(navigator, 'mediaDevices', devices)
    }
    Reflect.set(HTMLCanvasElement.prototype, 'captureStream', capture)
  }
}

test('the record button switches to video, records held, locks, and sends a round video', () => {
  withVideoRecording(() =>
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(openAnn).send(Message.TappedRecordButton())
      expect(s.model.recordMode).toBe('Video')
      // Held: it records what the button shows, held.
      s.send(Message.HeldRecord())
      expect(Option.getOrUndefined(s.model.recording)).toMatchObject({
        kind: 'Video',
        held: true,
        send: false,
      })
      s.send(Message.DraggedRecording({ cancelling: true }))
      expect(Option.getOrUndefined(s.model.recording)?.cancelling).toBe(true)
      // The flip: to the back camera; one that would not open leaves the
      // front one, as the recorder says.
      s.send(Message.FoundCameras({ count: 2 })).send(
        Message.ClickedFlipCamera(),
      )
      expect(Option.getOrUndefined(s.model.recording)).toMatchObject({
        cameras: 2,
        front: false,
      })
      s.send(Message.FacedCamera({ front: true }))
      expect(Option.getOrUndefined(s.model.recording)?.front).toBe(true)
      // Dragged up: hands-free (letting go then tells nothing: the lock
      // ended the press, as recordButton.test.ts shows).
      s.send(Message.LockedRecording()).send(
        Message.VideoTicked({ elapsed: 3 }),
      )
      expect(Option.getOrUndefined(s.model.recording)).toMatchObject({
        held: false,
        cancelling: false,
        send: false,
        elapsed: 3,
      })
      // Locked, the button is Send: a tap sends.
      s.send(Message.TappedRecordButton())
      expect(Option.getOrUndefined(s.model.recording)?.send).toBe(true)
      const round = new File(['mp4'], 'round.mp4', { type: 'video/mp4' })
      const still = new Blob(['jpeg'], { type: 'image/jpeg' })
      s.send(
        Message.RecordedVideo({ file: round, duration: 3.2, side: 384, still }),
      ).keepPending(SendMedia)
      expect(Option.isNone(s.model.recording)).toBe(true)
      expect(
        s.pending
          .filter(item => item.command.name === 'SendMedia')
          .map(item => {
            const args = Object(item.command.args)
            return [
              Reflect.get(args, 'kind'),
              Reflect.get(args, 'duration'),
              Reflect.get(args, 'side'),
              Reflect.get(args, 'still') === still,
            ]
          }),
      ).toEqual([['videoNote', 3.2, 384, true]])
      s.resolve(
        SendMedia,
        Message.FailedSend({ id: 'a:1', text: '', error: 'test' }),
      )
      // Locked, a long press on Send sends too; one dragged away does not.
      s.send(Message.HeldRecord())
        .send(Message.LockedRecording())
        .send(Message.ReleasedRecording({ cancel: true }))
      expect(Option.getOrUndefined(s.model.recording)?.send).toBe(false)
      s.send(Message.ReleasedRecording({ cancel: false }))
      expect(Option.getOrUndefined(s.model.recording)?.send).toBe(true)
      s.send(Message.ClickedCancelRecording())
      // Held and let go: it sends at once.
      s.send(Message.HeldRecord()).send(
        Message.ReleasedRecording({ cancel: false }),
      )
      expect(Option.getOrUndefined(s.model.recording)).toMatchObject({
        held: false,
        send: true,
      })
      // Too short to be a message: nothing goes.
      s.send(Message.RecordedVideo({ file: round, duration: 0.2, side: 384 }))
      expect(s.pending).toEqual([])
      // Let go far to the left: cancelled.
      s.send(Message.HeldRecord()).send(
        Message.ReleasedRecording({ cancel: true }),
      )
      expect(Option.isNone(s.model.recording)).toBe(true)
      // Enter on the button: hands-free, then Send.
      s.send(Message.PressedRecordKey())
      expect(Option.getOrUndefined(s.model.recording)).toMatchObject({
        kind: 'Video',
        held: false,
        send: false,
      })
      s.send(Message.PressedRecordKey())
      expect(Option.getOrUndefined(s.model.recording)?.send).toBe(true)
      s.send(Message.ClickedCancelRecording()).send(
        Message.TappedRecordButton(),
      )
      expect(s.model.recordMode).toBe('Voice')
    }).pipe(Effect.scoped, Effect.runSync),
  )
})

test('a page that cannot record round videos stays on voice and says so', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(openAnn).send(Message.TappedRecordButton())
    expect(s.model.recordMode).toBe('Voice')
    expect(s.model.notice).toBe('Video messages cannot be recorded here')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the record button shows its mode, and a round video records in a circle', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(UiStruct.evolve(openAnn, { recordMode: 'Video' }))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('button', { name: 'Record video message' }))
      .toHaveAttribute(
        'title',
        'Hold to record video. Click to switch to audio.',
      )
    s.given(
      UiStruct.evolve(openAnn, {
        recordMode: 'Video',
        recording: Option.some({
          kind: 'Video' as const,
          send: false,
          elapsed: 2.5,
          levels: [],
          held: true,
          cancelling: false,
          front: true,
          cameras: 2,
        }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(RecordVideo({ send: false, front: true }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('img', { name: 'Camera' }))
      .toExist()
      .expect(HtmlLocator.role('status', { name: 'Recording video message' }))
      .toHaveText(/Slide to cancel/)
      .expect(HtmlLocator.role('button', { name: 'Send video message' }))
      .toExist()
      // Two cameras: the flip, as in Telegram, to the back one (as it is,
      // not mirrored) while it records.
      .click(HtmlLocator.role('button', { name: 'Switch camera' }))
      .expectMount(RecordVideo({ send: false, front: false }))
  }).pipe(Effect.scoped, Effect.runSync)
})
