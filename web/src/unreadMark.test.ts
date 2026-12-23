import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { LoadBots } from './botCalls'
import type { ChatLine } from './chatFace'
import { LoadAround } from './commands'
// main.ts first: the page's modules import each other.
import {
  App,
  LoadHistory,
  LoadPresence,
  MarkRead,
  Message,
  type Model,
  initialModel,
} from './main'
import { type UnreadMark, markAround, markOf, markPage } from './unreadMark'

const line = (id: string, mine = false): ChatLine => ({
  id,
  text: `text ${id}`,
  time: '12:00',
  mine,
  date: 1_700_000_000 + Number(id),
})

const begun = (unread: number): UnreadMark =>
  Option.getOrThrow(markOf('a:b', unread))

test('the line is counted back from the newest, over the account’s own', () => {
  expect(Option.isNone(markOf('a:b', 0))).toBe(true)
  const lines = [line('1'), line('2'), line('3', true), line('4'), line('5')]
  expect(markPage(begun(2), lines)).toEqual({
    chatId: 'a:b',
    messageId: '4',
    older: 0,
    opensHere: true,
  })
  expect(markPage(begun(3), lines).messageId).toBe('2')
})

test('unread messages older than what is loaded are found on their page', () => {
  const first = markPage(begun(5), [line('8'), line('9', true), line('10')])
  // The thread opens at its newest message then.
  expect(first).toEqual({ chatId: 'a:b', older: 3, opensHere: false })
  const found = markPage(first, [line('4'), line('5'), line('6'), line('7')])
  expect(found.messageId).toBe('5')
  // Found once, it stays.
  expect(markPage(found, [line('1')])).toEqual(found)
})

const signedIn: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram' as const,
      chats: [{ id: 'a:b', title: 'Bea', kind: 'Dialog' as const }],
    },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready' as const },
  settings: { ghost: true, ghostChats: [], streamer: false },
  faces: [
    {
      id: 'a:b',
      time: '12:00',
      preview: 'text 3',
      unread: 2,
      receipt: 'none' as const,
      lines: [line('1'), line('2'), line('3')],
    },
  ],
})

test('it stands while the chat is open, and is not new again in ghost mode', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const settle = () => {
      s.resolve(LoadPresence, Message.CompletedQuietly()).resolve(
        LoadBots,
        Message.CompletedQuietly(),
      )
    }
    s.given(signedIn).send(Message.ClickedChat({ id: 'a:b' }))
    settle()
    expect(Option.getOrThrow(s.model.unreadMark)).toMatchObject({
      messageId: '2',
      opensHere: true,
    })
    // Its end seen, the thread follows what comes.
    s.send(Message.ScrolledThread({ id: 'a:b', first: 0, atEnd: true }))
    expect(Option.getOrThrow(s.model.unreadMark)).toMatchObject({
      messageId: '2',
      opensHere: false,
    })
    s.send(Message.ClickedBack())
    expect(Option.isNone(s.model.unreadMark)).toBe(true)
    s.send(Message.ClickedChat({ id: 'a:b' }))
    expect(Option.isNone(s.model.unreadMark)).toBe(true)
    settle()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('around the last message read, the line is over the next one of theirs', () => {
  const mark = { ...begun(5), older: 3, opensHere: false, seeking: '3' }
  const lines = [line('2'), line('3'), line('4', true), line('5'), line('6')]
  const after = (item: ChatLine) => Number(item.id) > 3
  const found = { chatId: 'a:b', messageId: '5', older: 0, opensHere: true }
  expect(markAround(mark, lines, after)).toEqual(Option.some(found))
  // The one read is deleted: what comes after it is told by its place.
  const gone = lines.filter(item => item.id !== '3')
  expect(markAround(mark, gone, after)).toEqual(Option.some(found))
  expect(Option.isNone(markAround(mark, lines.slice(0, 3), after))).toBe(true)
})

const farBehind: Model = UiStruct.evolve(signedIn, {
  settings: { ghost: false, ghostChats: [], streamer: false },
  faces: faces =>
    faces.map(face => ({
      ...face,
      unread: 90,
      readInbox: '10',
      lines: [],
    })),
})
const newestPage = Message.LoadedHistory({
  id: 'a:b',
  lines: [line('99'), line('100')],
  oldestId: '99',
})

test('unread messages past the newest page: the chat opens around the last read, and reads nothing before', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(farBehind)
      .send(Message.ClickedChat({ id: 'a:b' }))
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(LoadPresence, Message.CompletedQuietly())
      .resolve(LoadHistory, newestPage)
    const pending = s.pending.map(item => item.command.name)
    expect(pending).toContain('LoadAround')
    expect(pending).not.toContain('MarkRead')
    s.resolve(
      LoadAround,
      Message.LoadedAround({
        id: 'a:b',
        messageId: '10',
        lines: [line('9'), line('10'), line('11'), line('12')],
        oldestId: '9',
        newest: false,
        unread: true,
      }),
    )
    expect(Option.getOrThrow(s.model.unreadMark)).toEqual({
      chatId: 'a:b',
      messageId: '11',
      older: 0,
      opensHere: true,
    })
    // No message is highlighted, as one jumped to is.
    expect(Option.isNone(s.model.jump)).toBe(true)
    s.resolve(MarkRead, Message.CompletedQuietly())
  }).pipe(Effect.scoped, Effect.runSync)
})

test('that place not to be had, the chat stays at its newest and reads them', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(farBehind)
      .send(Message.ClickedChat({ id: 'a:b' }))
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(LoadPresence, Message.CompletedQuietly())
      .resolve(LoadHistory, newestPage)
      .resolve(LoadAround, Message.FailedAround({ id: 'a:b', messageId: '10' }))
      .resolve(MarkRead, Message.CompletedQuietly())
    expect(s.model.error).toBe('')
    expect(s.model.faces[0]?.lines.map(item => item.id)).toEqual(['99', '100'])
  }).pipe(Effect.scoped, Effect.runSync)
})
