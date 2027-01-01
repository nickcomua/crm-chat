/**
 * Search by sender ("Messages from", the search's member picker), a
 * message's Details, and a chat's Deleted messages.
 */
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { type ChatLine, type StoredFace } from './chatFace'
import { CopyText, SearchInChat } from './commands'
import { ClearDeleted, LoadDeleted, LoadKeptStill } from './deleted'
import { LoadDetails } from './details'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
import { App, Message, type Model, backMessage, initialModel } from './main'
import {
  type MessageDetails,
  byteSize,
  chatSearchKey,
  clockLength,
  detailRows,
  fullTime,
} from './messageInfo'
import { RecordButton } from './recordButton'
import {
  LoadMembers,
  memberSearchSubscriptions,
  pickerMembers,
} from './senderSearch'
import { WatchThread } from './threadWatch'

const quiet = Message.CompletedQuietly()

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

const bob = { id: 'user:9', name: 'Bob' }
const cid = { id: 'user:10', name: 'Cid' }

const account = {
  id: 'a',
  title: 'Me',
  network: 'telegram',
  chats: [
    { id: 'a:1', title: 'Ann', kind: 'Dialog' },
    { id: 'a:2', title: 'Team', kind: 'Group' },
  ],
} satisfies typeof import('./telegram').Account.Type

/** The group Team open: Bob's question, a message of this account's, and one of Bob's Telegram deleted. */
const team: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [account],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
  maybeOpenChatId: Option.some('a:2'),
  faces: [
    face('a:1', { order: '10' }),
    face('a:2', {
      order: '20',
      history: 'Loaded',
      lines: [
        line('1048576', 'Question?', { sender: bob }),
        line('2097152', 'Mine', { mine: true }),
        line('3145728', 'Gone now', { sender: bob, deleted: true }),
      ],
    }),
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

const details: MessageDetails = {
  id: '1048576',
  messageId: '1',
  chatId: '-1002',
  date: 1_700_000_000,
  editDate: 1_700_000_060,
  sender: { id: 'user:9', number: '9', name: 'Bob', username: 'bob' },
  signature: '',
  views: 0,
  forwards: 0,
  replies: 2,
  autoDeleteIn: 0,
  file: {
    name: 'notes.pdf',
    size: 1536,
    mime: 'application/pdf',
    width: 0,
    height: 0,
    duration: 0,
    downloaded: true,
  },
  link: 'https://t.me/c/2/1',
  linkPublic: false,
}

test('"Messages from" searches one member\'s messages, and words narrow them', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(team).send(
      Message.ClickedMessagesFrom({ chatId: 'a:2', sender: bob }),
    )
    expect(s.model.headerTool).toBe('Search')
    expect(s.model.chatSearch.sender).toEqual(bob)
    // No words: every one of Bob's messages.
    expect(pendingArgs(s, 'SearchInChat')).toEqual([
      { accountId: 'a', chatId: 'a:2', query: '', sender: 'user:9' },
    ])
    s.resolve(
      SearchInChat,
      Message.FoundInChat({
        chatId: 'a:2',
        query: '',
        sender: 'user:9',
        lines: [
          line('3145728', 'Gone now', { sender: bob }),
          line('1048576', 'Question?', { sender: bob }),
        ],
      }),
    )
    expect(s.model.chatSearch.results).toHaveLength(2)
    expect(Option.getOrUndefined(s.model.jump)?.messageId).toBe('3145728')
    s.send(Message.SteppedChatResult({ step: 1 }))
    expect(Option.getOrUndefined(s.model.jump)?.messageId).toBe('1048576')

    // Words typed with "from:" search Bob's messages for them.
    s.send(Message.UpdatedChatQuery({ value: 'quest' })).send(
      Message.ChatSearchPaused({ chatId: 'a:2', query: 'quest' }),
    )
    expect(s.model.chatSearch.searched).toBe(chatSearchKey('quest', bob))
    expect(pendingArgs(s, 'SearchInChat')).toEqual([
      { accountId: 'a', chatId: 'a:2', query: 'quest', sender: 'user:9' },
    ])
    // An answer for everyone's messages is not this search's.
    s.resolve(
      SearchInChat,
      Message.FoundInChat({ chatId: 'a:2', query: 'quest', lines: [] }),
    )
    expect(s.model.chatSearch.status).toBe('Loading')

    // Words cleared, "from:" stays: Bob's messages again.
    s.send(Message.UpdatedChatQuery({ value: '' }))
    expect(s.model.chatSearch.results).toHaveLength(2)
    s.send(Message.ChatSearchPaused({ chatId: 'a:2', query: '' }))
    expect(pendingArgs(s, 'SearchInChat')).toEqual([
      { accountId: 'a', chatId: 'a:2', query: '', sender: 'user:9' },
    ])
    s.resolve(
      SearchInChat,
      Message.FoundInChat({
        chatId: 'a:2',
        query: '',
        sender: 'user:9',
        lines: [],
      }),
    )

    // Taken off, the search is for words alone.
    s.send(Message.ClearedSearchSender())
    expect(s.model.chatSearch.sender).toBeUndefined()
    expect(s.model.chatSearch.status).toBe('Idle')
    expect(s.pending).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the search picks a member by name, then shows their messages', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(UiStruct.evolve(team, { headerTool: 'Search' })).send(
      Message.ClickedSearchByMember(),
    )
    expect(s.model.chatSearch.picking).toBe(true)
    expect(pendingArgs(s, 'LoadMembers')).toEqual([
      { accountId: 'a', chatId: 'a:2', query: '' },
    ])
    s.resolve(
      LoadMembers,
      Message.LoadedMembers({ chatId: 'a:2', query: '', members: [bob, cid] }),
    )
    expect(pickerMembers(s.model)).toEqual([bob, cid])
    // Back closes the picker before the search.
    expect(backMessage(s.model)).toEqual(
      Option.some(Message.ClickedSearchByMember()),
    )

    // Typing filters what is there and, after a pause, asks Telegram.
    s.send(Message.UpdatedChatQuery({ value: 'ci' }))
    expect(pickerMembers(s.model)).toEqual([cid])
    expect(memberSearchSubscriptions(s.model)).toHaveLength(1)
    s.send(Message.MemberSearchPaused({ chatId: 'a:2', query: 'ci' }))
    expect(memberSearchSubscriptions(s.model)).toHaveLength(0)
    s.resolve(
      LoadMembers,
      Message.LoadedMembers({ chatId: 'a:2', query: 'ci', members: [cid] }),
    )

    s.send(Message.ChoseSearchSender({ sender: cid }))
    expect(s.model.chatSearch.picking).toBeUndefined()
    expect(s.model.chatSearch.sender).toEqual(cid)
    expect(s.model.chatSearch.query).toBe('')
    expect(pendingArgs(s, 'SearchInChat')).toEqual([
      { accountId: 'a', chatId: 'a:2', query: '', sender: 'user:10' },
    ])
    s.resolve(
      SearchInChat,
      Message.FoundInChat({
        chatId: 'a:2',
        query: '',
        sender: 'user:10',
        lines: [],
      }),
    )
    expect(s.model.chatSearch.status).toBe('Done')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a group message\'s menu has "Messages from" and Details, a dialog\'s has neither "from"', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(team, {
        messageMenu: Option.some({
          chatId: 'a:2',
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
      .expect(HtmlLocator.role('menuitem', { name: 'Messages from Bob' }))
      .toExist()
      .click(HtmlLocator.role('menuitem', { name: 'Details' }))
    expect(pendingArgs(s, 'LoadDetails')).toEqual([
      { accountId: 'a', chatId: 'a:2', messageId: '1048576' },
    ])
    const dialog = HtmlLocator.role('dialog', { name: 'Message details' })
    s.expect(dialog)
      .toHaveText(/Asking Telegram/)
      .resolve(
        LoadDetails,
        Message.LoadedDetails({ chatId: 'a:2', messageId: '1048576', details }),
      )
      .expect(dialog)
      .toHaveText(/Bob \(@bob\)/)
      .expect(dialog)
      .toHaveText(/notes\.pdf/)
      .expect(dialog)
      .toHaveText(/1\.5 KB/)
      .expect(dialog)
      .toHaveText(/application\/pdf/)
      .click(HtmlLocator.role('button', { name: 'Copy link' }))
    expect(pendingArgs(s, 'CopyText')).toEqual([{ text: 'https://t.me/c/2/1' }])
    s.resolve(CopyText, quiet).click(
      HtmlLocator.role('button', { name: 'Copy Message ID' }),
    )
    expect(pendingArgs(s, 'CopyText')).toEqual([{ text: '1' }])
    s.resolve(CopyText, quiet)
      .click(HtmlLocator.role('button', { name: 'Close' }))
      .expect(dialog)
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Details of a deleted message show what was kept, without asking Telegram', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(team).send(
      Message.ClickedDetails({ chatId: 'a:2', messageId: '3145728' }),
    )
    expect(Option.getOrUndefined(s.model.details)?.status).toBe('Kept')
    expect(s.pending).toEqual([])
    // A message Telegram no longer has: the kept copy's details show.
    s.send(Message.ClosedDetails()).send(
      Message.ClickedDetails({ chatId: 'a:2', messageId: '1048576' }),
    )
    s.resolve(
      LoadDetails,
      Message.FailedDetails({ chatId: 'a:2', messageId: '1048576' }),
    )
    expect(Option.getOrUndefined(s.model.details)?.status).toBe('Kept')
    expect(backMessage(s.model)).toEqual(Option.some(Message.ClosedDetails()))
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a dialog has no "Messages from"', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(team, {
        maybeOpenChatId: Option.some('a:1'),
        faces: [
          face('a:1', {
            history: 'Loaded',
            lines: [
              line('1048576', 'Hi', { sender: { id: 'user:5', name: 'Ann' } }),
            ],
          }),
        ],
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
      .expect(HtmlLocator.role('menuitem', { name: 'Details' }))
      .toExist()
      .expect(HtmlLocator.role('menuitem', { name: 'Messages from Ann' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('Deleted messages lists what Telegram deleted, goes to one, and clears them', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const kept = line('3145728', 'Gone now', { sender: bob, deleted: true })
    const photo = line('4194304', '', {
      sender: bob,
      deleted: true,
      media: {
        kind: 'photo',
        fileId: -77,
        width: 800,
        height: 600,
        duration: 0,
        name: '',
        mime: 'image/jpeg',
        size: 4,
        caption: '',
        secret: false,
        spoiler: false,
      },
    })
    s.given(team).send(Message.ClickedDeletedMessages({ chatId: 'a:2' }))
    expect(pendingArgs(s, 'LoadDeleted')).toEqual([
      { accountId: 'a', chatId: 'a:2' },
    ])
    s.resolve(
      LoadDeleted,
      Message.LoadedDeleted({ chatId: 'a:2', lines: [photo, kept] }),
    )
    expect(Option.getOrUndefined(s.model.deletedList)?.lines).toHaveLength(2)
    // The kept photo's file loads for its row.
    expect(pendingArgs(s, 'LoadKeptStill')).toEqual([
      { accountId: 'a', fileId: -77, mime: 'image/jpeg', key: 'a:-77' },
    ])
    s.resolve(
      LoadKeptStill,
      Message.LoadedFile({ key: 'a:-77', url: 'blob:x' }),
    )

    // A row goes to the message in the thread.
    s.send(Message.ClickedDeletedLine({ chatId: 'a:2', messageId: '3145728' }))
    expect(s.model.deletedList).toEqual(Option.none())
    expect(Option.getOrUndefined(s.model.jump)?.messageId).toBe('3145728')

    // Clear asks first, then forgets them here too.
    s.send(Message.ClickedDeletedMessages({ chatId: 'a:2' })).resolve(
      LoadDeleted,
      Message.LoadedDeleted({ chatId: 'a:2', lines: [kept] }),
    )
    s.send(Message.ClickedClearDeleted())
    expect(Option.getOrUndefined(s.model.deletedList)?.confirming).toBe(true)
    expect(backMessage(s.model)).toEqual(
      Option.some(Message.CancelledClearDeleted()),
    )
    s.send(Message.ConfirmedClearDeleted())
    expect(pendingArgs(s, 'ClearDeleted')).toEqual([
      { accountId: 'a', chatId: 'a:2' },
    ])
    s.resolve(ClearDeleted, Message.ClearedDeleted({ chatId: 'a:2' }))
    expect(Option.getOrUndefined(s.model.deletedList)?.lines).toEqual([])
    expect(
      s.model.faces
        .find(item => item.id === 'a:2')
        ?.lines.map(item => item.text),
    ).toEqual(['Question?', 'Mine'])
    expect(s.model.notice).toBe('Deleted messages cleared')
  }).pipe(Effect.scoped, Effect.runSync)
})

test("the chat's menu opens Deleted messages, with Clear asking first", () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(team)
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .click(HtmlLocator.role('button', { name: 'Deleted messages' }))
    const panel = HtmlLocator.role('dialog', { name: 'Deleted messages' })
    s.expect(panel)
      .toHaveText(/Loading/)
      .resolve(
        LoadDeleted,
        Message.LoadedDeleted({
          chatId: 'a:2',
          lines: [line('3145728', 'Gone now', { sender: bob, deleted: true })],
        }),
      )
      .expect(panel)
      .toHaveText(/Gone now/)
      .expect(panel)
      .toHaveText(/1 message/)
      .click(HtmlLocator.role('button', { name: 'Clear' }))
      .expect(
        HtmlLocator.role('alertdialog', { name: 'Clear deleted messages' }),
      )
      .toExist()
      .click(HtmlLocator.role('button', { name: 'Clear' }))
    expect(pendingArgs(s, 'ClearDeleted')).toEqual([
      { accountId: 'a', chatId: 'a:2' },
    ])
    s.resolve(ClearDeleted, Message.ClearedDeleted({ chatId: 'a:2' }))
      .expect(panel)
      .toHaveText(/No deleted messages kept/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('details read as AyuGram writes them', () => {
  const sent = new Date(2026, 11, 12, 14, 3, 27).getTime() / 1000
  expect(fullTime(sent)).toBe('12 Dec 2026, 14:03:27')
  expect(byteSize(512)).toBe('512 B')
  expect(byteSize(1536)).toBe('1.5 KB')
  expect(byteSize(12_900_000)).toBe('12.3 MB')
  expect(clockLength(7)).toBe('0:07')
  expect(clockLength(3723)).toBe('1:02:03')
  expect(chatSearchKey(' hi ', undefined)).toBe('hi')
  expect(chatSearchKey('hi', bob)).toBe('user:9\u0000hi')

  const rows = detailRows(
    line('1048576', 'Question?'),
    details,
    'a:-1002',
    'telegram',
  )
  const value = (label: string) => rows.find(row => row.label === label)
  expect(value('Message ID')).toEqual({
    label: 'Message ID',
    value: '1',
    copy: '1',
  })
  expect(value('From')?.value).toBe('Bob (@bob)')
  expect(value('Sender ID')?.copy).toBe('9')
  expect(value('Chat ID')?.value).toBe('-1002')
  expect(value('Replies')?.value).toBe('2')
  expect(value('Views')).toBeUndefined()
  expect(value('Edited')?.value).toBe(fullTime(1_700_000_060))

  // A kept copy: what the page has, and its Telegram number from its id.
  const kept = detailRows(
    line('3145728', 'Gone now', { sender: bob, deleted: true }),
    undefined,
    'a:-1002',
    'telegram',
  )
  expect(kept.map(row => row.label)).toEqual([
    'Sent',
    'Deleted',
    'Message ID',
    'From',
    'Sender ID',
    'Chat ID',
  ])
  expect(kept.find(row => row.label === 'Message ID')?.value).toBe('3')

  // Another network's message has an id of its own, and is deleted there.
  const other = detailRows(
    line('3EB01B97', 'Gone now', { sender: bob, deleted: true }),
    undefined,
    'a:-1002',
    'whatsapp',
  )
  expect(other.find(row => row.label === 'Message ID')?.copy).toBe('3EB01B97')
  expect(other.find(row => row.label === 'Deleted')?.value).toBe(
    'in WhatsApp · kept here',
  )
})

test('a translation that is the text itself says there was nothing to translate', () => {
  const shown = (translation: string) =>
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(
        UiStruct.evolve(team, {
          translations: { 'a:2/1048576': translation },
        }),
      )
        .expectMount(SwipeGestures({ back: true, reply: true }))
        .expectMount(WatchThread({ first: '1048576' }))
        .expectMount(EmojiField({ text: '' }))
        .expectMount(RecordButton({}))
      return s.expect(HtmlLocator.role('note', { name: 'Translation' }))
    })
  Effect.gen(function* () {
    ;(yield* shown('Question?')).toHaveText(
      'There is nothing to translate here.',
    )
    ;(yield* shown('Une question ?')).toHaveText('Une question ?')
    // Whichever the network is: Telegram is not named.
    ;(yield* shown('failed')).toHaveText(
      'This message could not be translated.',
    )
  }).pipe(Effect.scoped, Effect.runSync)
})
