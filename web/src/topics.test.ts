import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { UiStruct } from 'effect/ui'
import { HtmlCommand } from 'effect/ui/html'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { LoadBots } from './botCalls'
import { type ChatLine, LiveEvent, type StoredFace } from './chatFace'
import { ChangeChat, LoadAround, SearchInChat, StoreSettings } from './commands'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
import {
  App,
  LoadHistory,
  MarkRead,
  Message,
  type Model,
  SendMessage,
  initialModel,
} from './main'
import { seenHere } from './noticed'
import { shownFace } from './readHere'
import { RecordButton } from './recordButton'
import { shownAfter } from './rowsOnScreen'
import { WatchThread } from './threadWatch'
import type { ForumTopic } from './topicSchema'
import {
  LoadTopic,
  LoadTopics,
  OpenComments,
  TdTopic,
  baseChatId,
  inThread,
  isThread,
  isTopicList,
  routeLive,
  sortTopics,
  threadRoot,
  topicFrom,
  topicRowKeys,
  unreadRow,
} from './topics'
import { isTopicQuiet } from './topicsHere'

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

const topic = (
  id: number,
  name: string,
  extra: Partial<ForumTopic> = {},
): ForumTopic => ({
  id,
  name,
  color: 0x6f_b9_f0,
  pinned: false,
  unread: 0,
  mentions: 0,
  order: String(id),
  readOutbox: '0',
  muted: false,
  ...extra,
})

const account = {
  id: 'a',
  title: 'Me',
  network: 'telegram',
  chats: [
    { id: 'a:5', title: 'Makers', kind: 'Group' },
    { id: 'a:6', title: 'News', kind: 'Channel' },
  ],
} satisfies typeof import('./telegram').Account.Type

/** A forum (Makers, shown as topics) and a channel with comments (News). */
const signedIn: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [account],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
  faces: [
    face('a:5', { order: '20', forum: true, thread: 't3', preview: 'soon' }),
    face('a:6', { order: '10' }),
  ],
})

const general = topic(1, 'General', { general: true, color: 0 })
const plans = topic(3, 'Plans', {
  unread: 2,
  last: line('4194304', 'soon', {
    thread: 't3',
    date: 1_700_000_100,
    sender: { id: 'user:9', name: 'Bob' },
  }),
})

/** The forum's topic list, loaded and open. */
const topicsOpen: Model = UiStruct.evolve(signedIn, {
  maybeOpenChatId: Option.some('a:5~topics'),
  topics: {
    'a:5': {
      status: 'Loaded',
      topics: [plans, general],
      total: 2,
      more: 'Idle',
    },
  },
  threads: {
    'a:5~t1': { chatId: 'a:5', title: 'General', general: true, color: 0 },
    'a:5~t3': { chatId: 'a:5', title: 'Plans', color: 0x6f_b9_f0 },
  },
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

const openId = (model: Model) => Option.getOrUndefined(model.maybeOpenChatId)

test('a thread is its chat with a suffix', () => {
  expect(baseChatId('a:5~t3')).toBe('a:5')
  expect(baseChatId('a:5')).toBe('a:5')
  expect(isTopicList('a:5~topics')).toBe(true)
  expect(isThread('a:5~topics')).toBe(false)
  expect(isThread('a:5~t3')).toBe(true)
  expect(isThread('a:7~c3145728')).toBe(true)
  expect(threadRoot('t3')).toBe('3145728')
  expect(threadRoot('c3145728')).toBe('3145728')
  // A reply to the thread's own first message quotes nothing.
  const reply = line('5242880', 'yes', {
    reply: { messageId: '3145728', sender: 'News', text: 'post' },
  })
  expect(inThread(reply, 'c3145728').reply).toBeUndefined()
  expect(inThread(reply, 't4').reply).toBeDefined()
})

test('topics sort pinned first, then by their newest message', () => {
  const sorted = sortTopics([
    topic(1, 'old', { last: line('1', 'a', { date: 10 }) }),
    topic(2, 'pinned', { pinned: true }),
    topic(3, 'new', { last: line('2', 'b', { date: 20 }) }),
  ])
  expect(sorted.map(item => item.name)).toEqual(['pinned', 'new', 'old'])
  const row = topicFrom({
    id: 4,
    name: 'Docs',
    color: 1,
    pinned: false,
    unread: 1,
    mentions: 0,
    order: '4',
    readOutbox: '0',
    muted: false,
    draft: '',
    last: {
      id: '4194305',
      text: 'see',
      outgoing: true,
      date: 1,
      thread: 't4',
      reply: { messageId: '4194304', sender: '', text: '' },
    },
  })
  // The topic's first message is no reply to quote; an empty draft is none.
  expect(row.last?.reply).toBeUndefined()
  expect(row.last?.mine).toBe(true)
  expect(row.draft).toBeUndefined()
})

test('a topic with a new message moves up without moving what is looked at', () => {
  const topics = sortTopics(
    Array.from({ length: 40 }, (_, n) =>
      topic(n, `Topic ${n}`, { last: line(String(n), 'a', { date: 100 - n }) }),
    ),
  )
  const newMessage = (id: number) =>
    sortTopics(
      topics.map(one =>
        one.id === id ? { ...one, last: line('99', 'b', { date: 200 }) } : one,
      ),
    )
  const rows = (all: ReadonlyArray<ForumTopic>) => ({
    ids: all.map(one => String(one.id)),
    keys: topicRowKeys(all),
  })
  const after = (id: number, scrolled: number) =>
    shownAfter(rows(topics), rows(newMessage(id)), scrolled)
  // At its top, the list stays there and shows the topic.
  expect(after(30, 0)).toEqual(['30', '0', '1', '2', '3'])
  // Scrolled down, the rows on the screen stay, the topmost one's going too.
  expect(after(30, 10)).toEqual(['10', '11', '12', '13', '14'])
  expect(after(10, 10)).toEqual(['9', '11', '12', '13', '14'])
})

test('a forum opens to its topics; a topic opens its thread, and Back goes up', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(signedIn).send(Message.ClickedChat({ id: 'a:5' }))
    expect(openId(s.model)).toBe('a:5~topics')
    // Not the forum's merged messages: its topics.
    expect(pendingArgs(s, 'LoadHistory')).toEqual([])
    expect(pendingArgs(s, 'LoadTopics')).toEqual([
      { accountId: 'a', chatId: 'a:5' },
    ])
    s.resolve(
      LoadTopics,
      Message.LoadedTopics({
        chatId: 'a:5',
        topics: [general, plans],
        total: 2,
        next: '1700000000:4194304:3',
        more: false,
      }),
    )
    expect(s.model.topics['a:5']?.topics.map(item => item.name)).toEqual([
      'Plans',
      'General',
    ])
    expect(s.model.threads['a:5~t3']?.title).toBe('Plans')
    // The list's end loads the next page.
    s.send(Message.ScrolledTopicsEnd({ chatId: 'a:5' }))
    expect(pendingArgs(s, 'LoadTopics')).toEqual([
      { accountId: 'a', chatId: 'a:5', next: '1700000000:4194304:3' },
    ])
    s.resolve(
      LoadTopics,
      Message.LoadedTopics({
        chatId: 'a:5',
        topics: [topic(9, 'Archive')],
        total: 3,
        more: true,
      }),
    )
    expect(s.model.topics['a:5']?.topics).toHaveLength(3)
    expect(s.model.topics['a:5']?.next).toBeUndefined()

    s.send(Message.ClickedTopic({ chatId: 'a:5', topicId: 3 }))
    expect(openId(s.model)).toBe('a:5~t3')
    expect(pendingArgs(s, 'LoadHistory')).toEqual([
      { accountId: 'a', chatId: 'a:5~t3' },
    ])
    // Read here, whatever Telegram counts yet.
    expect(unreadRow(s.model, 'a:5~t3')?.unread).toBe(0)
    s.resolve(
      LoadHistory,
      Message.LoadedHistory({
        id: 'a:5~t3',
        lines: [line('3145728', 'kick-off'), line('4194304', 'soon')],
      }),
    )
    expect(pendingArgs(s, 'MarkRead')).toEqual([
      { accountId: 'a', chatId: 'a:5~t3', messageIds: ['3145728', '4194304'] },
    ])
    s.resolve(MarkRead, quiet)

    // The composer sends into the topic.
    s.send(Message.UpdatedDraft({ value: 'on it' })).send(Message.ClickedSend())
    expect(pendingArgs(s, 'SendMessage')[0]).toMatchObject({
      accountId: 'a',
      chatId: 'a:5~t3',
      text: 'on it',
    })
    s.resolve(
      SendMessage,
      Message.SentMessage({
        id: 'a:5~t3',
        line: line('5242881', 'on it', { mine: true, sending: true }),
      }),
    )

    s.send(Message.ClickedBack())
    expect(openId(s.model)).toBe('a:5~topics')
    // The list is loaded: live updates keep it.
    expect(pendingArgs(s, 'LoadTopics')).toEqual([])
    s.send(Message.ClickedBack())
    expect(openId(s.model)).toBeUndefined()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('in ghost mode a topic opens without read receipts', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(topicsOpen, {
        settings: { ghost: false, ghostChats: ['a:5'], streamer: false },
      }),
    ).send(Message.ClickedTopic({ chatId: 'a:5', topicId: 3 }))
    s.resolve(
      LoadHistory,
      Message.LoadedHistory({ id: 'a:5~t3', lines: [line('4194304', 'soon')] }),
    )
    expect(pendingArgs(s, 'MarkRead')).toEqual([])
    // The network counts it still; here it is read, and its forum with it.
    expect(
      s.model.topics['a:5']?.topics.find(item => item.id === 3)?.unread,
    ).toBe(2)
    expect(unreadRow(s.model, 'a:5~t3')?.unread).toBe(0)
    expect(shownFace(s.model, 'a:5').unread).toBe(0)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a forum marked read in ghost mode is read with all its topics', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(topicsOpen, {
        settings: settings => ({ ...settings, ghost: true }),
        faces: faces =>
          faces.map(one =>
            one.id === 'a:5' ? { ...one, unread: 7, date: 1_700_000_100 } : one,
          ),
      }),
    ).send(Message.ClickedMarkRead({ chatId: 'a:5', read: true }))
    s.resolve(StoreSettings, Message.CompletedQuietly())
    expect(pendingArgs(s, 'MarkRead')).toEqual([])
    expect(shownFace(s.model, 'a:5').unread).toBe(0)
    expect(unreadRow(s.model, 'a:5~t3')?.unread).toBe(0)
    // One that was not loaded then was read too; what is newer is not.
    const late = (id: number, date: number) =>
      topic(id, `Late ${id}`, {
        unread: 3,
        last: line(String(id), 'words', { thread: `t${id}`, date }),
      })
    for (const [id, date, unread] of [
      [8, 1_700_000_050, 0],
      [9, 1_700_000_200, 3],
    ] as const) {
      s.send(Message.LoadedTopic({ chatId: 'a:5', topic: late(id, date) }))
      expect(unreadRow(s.model, `a:5~t${id}`)?.unread).toBe(unread)
    }
    // The network counting less was read elsewhere: the next one is new.
    s.send(
      Message.LoadedTopic({ chatId: 'a:5', topic: { ...plans, unread: 0 } }),
    )
    expect(unreadRow(s.model, 'a:5~t3')?.unread).toBe(0)
    s.send(
      Message.LoadedTopic({ chatId: 'a:5', topic: { ...plans, unread: 1 } }),
    )
    expect(unreadRow(s.model, 'a:5~t3')?.unread).toBe(1)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a live message reaches its open topic and its row in the list', () => {
  const inTopic: Model = UiStruct.evolve(topicsOpen, {
    maybeOpenChatId: Option.some('a:5~t3'),
    faces: [
      ...topicsOpen.faces,
      face('a:5~t3', {
        history: 'Loaded',
        lines: [line('4194304', 'soon', { thread: 't3' })],
      }),
    ],
  })
  // Unit: a new message goes to its open thread too, without the quote of
  // the topic's first message.
  const routed = routeLive(inTopic, [
    LiveEvent.NewLine({
      chatId: 'a:5',
      line: line('5242880', 'here', {
        thread: 't3',
        reply: { messageId: '3145728', sender: '', text: '' },
      }),
    }),
    LiveEvent.Reactions({
      chatId: 'a:5',
      messageId: '4194304',
      reactions: [{ emoji: '👍', count: 1, chosen: false }],
    }),
  ])
  expect(
    routed.map(
      event => `${event._tag}:${'chatId' in event ? event.chatId : ''}`,
    ),
  ).toEqual([
    'NewLine:a:5',
    'NewLine:a:5~t3',
    'Reactions:a:5',
    'Reactions:a:5~t3',
  ])
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(inTopic).send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.NewLine({
            chatId: 'a:5',
            line: line('5242880', 'here', {
              thread: 't3',
              sender: { id: 'user:9', name: 'Bob' },
            }),
          }),
          LiveEvent.NewLine({
            chatId: 'a:5',
            line: line('6291456', 'hello all', {
              thread: 't1',
              date: 1_700_000_200,
            }),
          }),
        ],
      }),
    )
    // The open topic reads it at once.
    expect(pendingArgs(s, 'MarkRead')).toEqual([
      { accountId: 'a', chatId: 'a:5~t3', messageIds: ['5242880'] },
    ])
    s.resolve(MarkRead, quiet)
    const thread = s.model.faces.find(item => item.id === 'a:5~t3')
    expect(thread?.lines.map(item => item.text)).toEqual(['soon', 'here'])
    const rows = s.model.topics['a:5']?.topics ?? []
    // General's new message moves it up and counts unread; Plans is open.
    expect(rows.map(item => item.name)).toEqual(['General', 'Plans'])
    expect(rows.find(item => item.id === 1)?.unread).toBe(1)
    expect(rows.find(item => item.id === 3)?.unread).toBe(2)
    expect(rows.find(item => item.id === 3)?.last?.text).toBe('here')
    // The forum's own (merged) history is not loaded, so not marked read.
    expect(s.model.faces.find(item => item.id === 'a:5')?.lines).toEqual([])

    // Read on another device; renamed; a topic new to the list is asked for.
    s.send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.Topic({
            chatId: 'a:5',
            topicId: 1,
            state: {
              pinned: false,
              readInbox: '6291456',
              mentions: 0,
              muted: false,
            },
          }),
          LiveEvent.Topic({
            chatId: 'a:5',
            topicId: 3,
            info: { id: 3, name: 'Roadmap', color: 0x6f_b9_f0 },
          }),
          LiveEvent.Topic({
            chatId: 'a:5',
            topicId: 7,
            info: { id: 7, name: 'Fresh', color: 1 },
          }),
        ],
      }),
    )
    const after = s.model.topics['a:5']?.topics ?? []
    expect(after.find(item => item.id === 1)?.unread).toBe(0)
    expect(after.find(item => item.id === 3)?.name).toBe('Roadmap')
    expect(s.model.threads['a:5~t3']?.title).toBe('Roadmap')
    expect(pendingArgs(s, 'LoadTopic')).toEqual([
      { accountId: 'a', chatId: 'a:5', topicId: 7 },
    ])
    s.resolve(
      LoadTopic,
      Message.LoadedTopic({ chatId: 'a:5', topic: topic(7, 'Fresh') }),
    )
    expect(s.model.topics['a:5']?.topics).toHaveLength(3)

    // Deleted on another device: the open one gives way to the list.
    s.send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [LiveEvent.TopicGone({ chatId: 'a:5', topicId: 3 })],
      }),
    )
    const left = s.model.topics['a:5']
    expect(left?.topics.map(item => item.id)).not.toContain(3)
    expect(left?.topics).toHaveLength(2)
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('a:5~topics')
  }).pipe(Effect.scoped, Effect.runSync)
})

/** The channel News open, with a post that has two comments. */
const channelOpen: Model = UiStruct.evolve(signedIn, {
  maybeOpenChatId: Option.some('a:6'),
  faces: [
    face('a:5', { forum: true }),
    face('a:6', {
      history: 'Loaded',
      closed: 'AdminsOnly',
      lines: [
        line('1048576', 'Old news', { comments: 0 }),
        line('2097152', 'Big news', { comments: 2 }),
      ],
    }),
  ],
})

test("a post's comments open as a thread, and Back returns to the post", () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(channelOpen).send(
      Message.ClickedComments({ chatId: 'a:6', messageId: '2097152' }),
    )
    expect(pendingArgs(s, 'OpenComments')).toEqual([
      { accountId: 'a', chatId: 'a:6', messageId: '2097152' },
    ])
    s.resolve(
      OpenComments,
      Message.OpenedComments({
        chatId: 'a:6',
        messageId: '2097152',
        thread: {
          chatId: 'a:7~c3145728',
          title: 'News chat',
          count: 2,
          unread: 1,
        },
      }),
    )
    expect(openId(s.model)).toBe('a:7~c3145728')
    expect(s.model.threads['a:7~c3145728']).toEqual({
      chatId: 'a:6',
      title: 'Comments',
      postId: '2097152',
      count: 2,
    })
    expect(pendingArgs(s, 'LoadHistory')).toEqual([
      { accountId: 'a', chatId: 'a:7~c3145728' },
    ])
    s.resolve(
      LoadHistory,
      Message.LoadedHistory({
        id: 'a:7~c3145728',
        lines: [
          line('3145728', 'Big news', {
            sender: { id: 'chat:-6', name: 'News' },
          }),
          line('4194304', 'Nice', { thread: 'c3145728' }),
        ],
        complete: true,
      }),
    ).resolve(MarkRead, quiet)
    // Comments go to the discussion group's thread.
    s.send(Message.UpdatedDraft({ value: 'Agreed' })).send(
      Message.ClickedSend(),
    )
    expect(pendingArgs(s, 'SendMessage')[0]).toMatchObject({
      chatId: 'a:7~c3145728',
      text: 'Agreed',
    })
    s.resolve(
      SendMessage,
      Message.SentMessage({
        id: 'a:7~c3145728',
        line: line('4194305', 'Agreed', { mine: true, sending: true }),
      }),
    )
    // A new comment counts on the post live.
    s.send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.Reactions({
            chatId: 'a:6',
            messageId: '2097152',
            reactions: [],
            comments: 3,
          }),
        ],
      }),
    )
    expect(
      s.model.faces
        .find(item => item.id === 'a:6')
        ?.lines.find(item => item.id === '2097152')?.comments,
    ).toBe(3)
    expect(s.model.threads['a:7~c3145728']?.count).toBe(3)

    s.send(Message.ClickedBack())
    expect(openId(s.model)).toBe('a:6')
    expect(Option.getOrUndefined(s.model.jump)?.messageId).toBe('2097152')
    s.resolve(MarkRead, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the topic list shows its topics; a channel post shows its comments bar', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(topicsOpen)
      .expectMount(SwipeGestures({ back: true, reply: false }))
      .expect(HtmlLocator.role('button', { name: 'Topic Plans' }))
      .toHaveText(/Bob: soon/)
      .expect(HtmlLocator.role('button', { name: 'Topic General' }))
      .toExist()
      .expect(HtmlLocator.label('2 unread'))
      .toExist()
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/2 topics/)
      // The forum's row says which topic its newest message is in.
      .expect(HtmlLocator.role('region', { name: 'Chats' }))
      .toHaveText(/Plans · soon/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the header of the topic list has the menu of its row, and a search', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(topicsOpen)
      .expectMount(SwipeGestures({ back: true, reply: false }))
      .click(HtmlLocator.role('button', { name: 'Chat menu' }))
      .expect(HtmlLocator.role('menu', { name: 'Chat menu' }))
      .toHaveText(/Mute/)
      // What only the list can show is left to it.
      .expect(HtmlLocator.role('button', { name: 'Choose' }))
      .toBeAbsent()
      .click(HtmlLocator.role('button', { name: 'Search' }))
      .resolve(HtmlCommand.Focus, { found: true })
      .expect(HtmlLocator.role('menu', { name: 'Chat menu' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('searchbox', { name: 'Search messages' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a forum is searched from its topics, and what is found opens among its messages', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given({ ...topicsOpen, headerTool: 'Search' })
      .send(Message.UpdatedChatQuery({ value: 'soon' }))
      .send(Message.ChatSearchPaused({ chatId: 'a:5', query: 'soon' }))
    expect(pendingArgs(s, 'SearchInChat')).toEqual([
      { accountId: 'a', chatId: 'a:5', query: 'soon' },
    ])
    s.resolve(
      SearchInChat,
      Message.FoundInChat({ chatId: 'a:5', query: 'soon', lines: [] }),
    )
    // Nothing found: the topics stay.
    expect(openId(s.model)).toBe('a:5~topics')
    s.send(
      Message.FoundInChat({
        chatId: 'a:5',
        query: 'soon',
        lines: [line('4194304', 'soon')],
      }),
    )
    expect(openId(s.model)).toBe('a:5')
    expect(s.model.headerTool).toBe('Search')
    expect(s.model.chatSearch).toMatchObject({ query: 'soon', status: 'Done' })
    expect(pendingArgs(s, 'LoadAround')).toMatchObject([
      { chatId: 'a:5', messageId: '4194304' },
    ])
    s.resolve(HtmlCommand.Focus, { found: true })
      .resolve(LoadBots, Message.CompletedQuietly())
      .resolve(
        LoadAround,
        Message.LoadedAround({
          id: 'a:5',
          messageId: '4194304',
          lines: [line('4194304', 'soon')],
          oldestId: '4194304',
          newest: true,
        }),
      )
      .resolve(MarkRead, Message.CompletedQuietly())
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a forum that is deleted leaves the page with its topics open', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(topicsOpen).send(
      Message.DeletedChat({ accountId: 'a', chatId: 'a:5' }),
    )
    expect(openId(s.model)).toBeUndefined()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a topic shows its name over the forum, and a post its comments bar', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(channelOpen)
      .expectMount(SwipeGestures({ back: true, reply: false }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expect(HtmlLocator.role('button', { name: '2 comments' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Leave a comment' }))
      .toExist()
      .click(HtmlLocator.role('button', { name: '2 comments' }))
      .resolve(
        OpenComments,
        Message.FailedComments({ error: 'MSG_ID_INVALID' }),
      )
      .expect(HtmlLocator.role('region', { name: 'Open chat' }))
      .toHaveText(/Big news/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a post counts the comments its opened thread knows of, before Telegram resends the post', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(channelOpen, {
        threads: {
          'a:7~c3145728': {
            chatId: 'a:6',
            title: 'Comments',
            postId: '1048576',
            count: 1,
          },
        },
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: false }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expect(HtmlLocator.role('button', { name: '1 comment' }))
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Leave a comment' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a post counts the comments its opened thread shows, the post at its top aside', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(channelOpen, {
        threads: {
          'a:7~c3145728': {
            chatId: 'a:6',
            title: 'Comments',
            postId: '1048576',
            count: 0,
          },
        },
        faces: faces => [
          ...faces,
          face('a:7~c3145728', {
            history: 'Loaded',
            lines: [
              line('3145728', 'Old news'),
              line('4194304', 'first!'),
              line('5242880', 'second', { mine: true }),
            ],
          }),
        ],
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: false }))
      .expectMount(WatchThread({ first: '1048576' }))
      .expect(HtmlLocator.role('button', { name: '2 comments' }))
      .toHaveCount(2)
  }).pipe(Effect.scoped, Effect.runSync)
})

test("a topic's header names it under its forum, with Back to the topics", () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(topicsOpen, {
        maybeOpenChatId: Option.some('a:5~t3'),
        faces: [
          ...topicsOpen.faces,
          face('a:5~t3', {
            history: 'Loaded',
            lines: [line('4194304', 'soon', { thread: 't3' })],
          }),
        ],
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(WatchThread({ first: '4194304' }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(HtmlLocator.role('button', { name: 'Chat info' }))
      .toHaveText(/Plans\s*Makers/)
      .expect(HtmlLocator.role('button', { name: 'Back' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a topic opens at its first unread message, told by the last one read', () => {
  const read = { ...plans, unread: 1, unreadAtLeast: true, readInbox: '20' }
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(topicsOpen, {
        topics: {
          'a:5': { status: 'Loaded', topics: [read], total: 1, more: 'Idle' },
        },
      }),
    ).send(Message.ClickedTopic({ chatId: 'a:5', topicId: 3 }))
    expect(s.model.unreadMark).toMatchObject(
      Option.some({ chatId: 'a:5~t3', lastRead: '20' }),
    )
    expect(unreadRow(s.model, 'a:5~t3')).toMatchObject({
      unread: 0,
      unreadAtLeast: false,
    })
    s.resolve(
      LoadHistory,
      Message.LoadedHistory({
        id: 'a:5~t3',
        lines: [line('19', 'read'), line('4194304', 'soon')],
      }),
    )
    expect(s.model.unreadMark).toMatchObject(
      Option.some({ messageId: '4194304' }),
    )
    s.resolve(MarkRead, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the network’s own count of a topic is taken as it says it', () => {
  const told = (state: {
    readonly readInbox: string
    readonly unread?: number
    readonly unreadAtLeast?: boolean
  }) =>
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(topicsOpen).send(
        Message.ReceivedLive({
          accountId: 'a',
          events: [
            LiveEvent.Topic({
              chatId: 'a:5',
              topicId: 3,
              state: { pinned: false, mentions: 0, muted: false, ...state },
            }),
          ],
        }),
      )
      return s.model.topics['a:5']?.topics.find(item => item.id === 3)
    }).pipe(Effect.scoped, Effect.runSync)
  expect(
    told({ readInbox: '4194303', unread: 100, unreadAtLeast: true }),
  ).toMatchObject({ unread: 100, unreadAtLeast: true, readInbox: '4194303' })
  // Without one: none once it is read to its newest message.
  expect(told({ readInbox: '4194303' })?.unread).toBe(2)
  expect(told({ readInbox: '4194304' })?.unread).toBe(0)
})

test('a topic as the network half sends it keeps how far it is read, and that its count may be too low', () => {
  const sent = {
    id: 4,
    name: 'general',
    color: 0,
    pinned: false,
    unread: 100,
    unreadAtLeast: true,
    mentions: 0,
    order: '9000000000000000001',
    readInbox: '1200000000000000001',
    readOutbox: '0',
    muted: false,
  }
  const read = Schema.decodeSync(TdTopic)(sent)
  expect(topicFrom(read)).toMatchObject({
    unread: 100,
    unreadAtLeast: true,
    readInbox: '1200000000000000001',
  })
})

/** The forum as the owner saw it: the row counts apart from the topics. */
const apart = (ghost: boolean, rowUnread: number): Model =>
  UiStruct.evolve(topicsOpen, {
    settings: settings => ({ ...settings, ghost, toldReadHere: true }),
    faces: faces =>
      faces.map(one =>
        one.id === 'a:5'
          ? { ...one, unread: rowUnread, date: 1_700_000_100 }
          : one,
      ),
    topics: {
      'a:5': {
        status: 'Loaded',
        topics: [plans, { ...general, unread: 1, last: line('7', 'hello') }],
        total: 2,
        more: 'Idle',
      },
    },
  })

/** The network's next word on the forum's row. */
const rowSays = (unread: number, date = 1_700_000_100) =>
  Message.ReceivedLive({
    accountId: 'a',
    events: [
      LiveEvent.Preview({
        face: face('a:5', { order: '20', forum: true, unread, date }),
      }),
    ],
  })

const shown = (model: Model) => ({
  row: shownFace(model, 'a:5').unread,
  plans: unreadRow(model, 'a:5~t3')?.unread,
  general: unreadRow(model, 'a:5~t1')?.unread,
})

test.each([false, true])(
  'a forum’s row says what its topics say (ghost mode: %s)',
  ghost => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      // More than its topics have, as Telegram's own count of a forum does.
      s.given(apart(ghost, 18)).send(rowSays(18))
      expect(shown(s.model)).toEqual({ row: 3, plans: 2, general: 1 })
      s.send(Message.ReadTopic({ chatId: 'a:5', topicId: 3 }))
      expect(pendingArgs(s, 'MarkRead')).toEqual(
        ghost
          ? []
          : [{ accountId: 'a', chatId: 'a:5~t3', messageIds: ['4194304'] }],
      )
      expect(shown(s.model)).toEqual({ row: 1, plans: 0, general: 1 })
      expect(seenHere(s.model)['a:5~t3']).toBe(1_700_000_100)
      if (!ghost) {
        s.resolve(MarkRead, quiet)
      }
      // Late news of the row takes nothing back.
      s.send(rowSays(18))
      expect(shown(s.model)).toEqual({ row: 1, plans: 0, general: 1 })
      // What is new counts from there.
      const next = line('5242880', 'more', {
        thread: 't3',
        date: 1_700_000_200,
      })
      s.send(
        Message.ReceivedLive({
          accountId: 'a',
          events: [LiveEvent.NewLine({ chatId: 'a:5', line: next })],
        }),
      ).send(rowSays(19, 1_700_000_200))
      expect(shown(s.model)).toEqual({ row: 2, plans: 1, general: 1 })
    }).pipe(Effect.scoped, Effect.runSync)
  },
)

test.each([false, true])(
  '"Mark as read" on a forum reads its topics (ghost mode: %s)',
  ghost => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(apart(ghost, 3)).send(
        Message.ClickedMarkRead({ chatId: 'a:5', read: true }),
      )
      expect(shown(s.model)).toEqual({ row: 0, plans: 0, general: 0 })
      if (!ghost) {
        s.resolve(ChangeChat, quiet)
      }
      s.send(rowSays(3))
      expect(shown(s.model)).toEqual({ row: 0, plans: 0, general: 0 })
      // The network has taken it, and one more came.
      s.send(
        Message.ReceivedLive({
          accountId: 'a',
          events: [
            LiveEvent.Topic({
              chatId: 'a:5',
              topicId: 3,
              state: {
                pinned: false,
                mentions: 0,
                muted: false,
                readInbox: '4194304',
                unread: 0,
              },
            }),
            LiveEvent.NewLine({
              chatId: 'a:5',
              line: line('5242880', 'more', {
                thread: 't3',
                date: 1_700_000_200,
              }),
            }),
          ],
        }),
      ).send(rowSays(2, 1_700_000_200))
      expect(shown(s.model)).toEqual({ row: 1, plans: 1, general: 0 })
    }).pipe(Effect.scoped, Effect.runSync)
  },
)

test('what another own account wrote in a topic is not unread', () => {
  const two: Model = UiStruct.evolve(apart(false, 3), {
    accounts: accounts => [
      ...accounts.map(one => ({ ...one, user: '1' })),
      { ...account, id: 'b', title: 'Me 2', user: '9', chats: [] },
    ],
  })
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(two).send(rowSays(3))
    expect(shown(s.model)).toEqual({ row: 1, plans: 0, general: 1 })
    // Only what somebody else writes after it is.
    const next = line('5242880', 'more', {
      thread: 't3',
      date: 1_700_000_200,
      sender: { id: 'user:8', name: 'Eve' },
    })
    s.send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [LiveEvent.NewLine({ chatId: 'a:5', line: next })],
      }),
    ).send(rowSays(4, 1_700_000_200))
    expect(shown(s.model)).toEqual({ row: 2, plans: 1, general: 1 })
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a topic opened before its list was here is read all the same', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(apart(true, 3), {
        topics: {},
        maybeOpenChatId: Option.some('a:5~t3'),
      }),
    ).send(
      Message.LoadedHistory({
        id: 'a:5~t3',
        lines: [line('4194304', 'soon', { date: 1_700_000_100 })],
      }),
    )
    s.send(
      Message.LoadedTopics({
        chatId: 'a:5',
        topics: [plans, { ...general, unread: 1, last: line('7', 'hello') }],
        total: 2,
        more: false,
      }),
    )
    expect(shown(s.model)).toEqual({ row: 1, plans: 0, general: 1 })
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a topic is as quiet as its forum, unless it says otherwise', () => {
  const muted = (forum: boolean): Model =>
    UiStruct.evolve(topicsOpen, {
      faces: faces => faces.map(one => ({ ...one, muted: forum })),
    })
  const own = { muted: false }
  const follows = { muted: false, followsMute: true }
  expect(isTopicQuiet(muted(true), 'a:5', follows)).toBe(true)
  expect(isTopicQuiet(muted(false), 'a:5', follows)).toBe(false)
  expect(isTopicQuiet(muted(true), 'a:5', own)).toBe(false)
  expect(isTopicQuiet(muted(false), 'a:5', { muted: true })).toBe(true)
})

test('once the network took it, nothing of what was read here is left behind', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(apart(false, 3)).send(
      Message.ReadTopic({ chatId: 'a:5', topicId: 3 }),
    )
    expect(s.model.readHere['a:5~t3']).toBeDefined()
    s.resolve(
      MarkRead,
      Message.CompletedMarkRead({ accountId: 'a', chatId: 'a:5~t3' }),
    )
    expect(shown(s.model)).toEqual({ row: 1, plans: 0, general: 1 })
    expect(s.model.readHere['a:5~t3']).toBeUndefined()
    s.send(rowSays(1))
    expect(s.model.readHere).toEqual({})
    // The next one shows as the network says it, in the same second too.
    s.send(
      Message.LoadedTopic({
        chatId: 'a:5',
        topic: { ...plans, unread: 1, unreadAtLeast: true },
      }),
    )
    expect(unreadRow(s.model, 'a:5~t3')).toMatchObject({
      unread: 1,
      unreadAtLeast: true,
    })
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a message of the same second as the one read last is unread', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const read = { ...plans, unread: 0 }
    s.given(
      UiStruct.evolve(apart(false, 0), {
        topics: {
          'a:5': { status: 'Loaded', topics: [read], total: 1, more: 'Idle' },
        },
      }),
    ).send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.NewLine({
            chatId: 'a:5',
            line: line('5242880', 'more', {
              thread: 't3',
              date: 1_700_000_100,
            }),
          }),
          LiveEvent.Preview({
            face: face('a:5', {
              order: '20',
              forum: true,
              unread: 1,
              date: 1_700_000_100,
            }),
          }),
        ],
      }),
    )
    expect(shown(s.model)).toMatchObject({ row: 1, plans: 1 })
    expect(s.model.readHere).toEqual({})
  }).pipe(Effect.scoped, Effect.runSync)
})
