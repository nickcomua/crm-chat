import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { type Steps, Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

// First, as in the app: unseen.ts and main.ts import each other.
import './main'
import { LoadBots } from './botCalls'
import { LiveEvent, type StoredFace } from './chatFace'
import { App, MarkRead, Message, type Model, initialModel } from './main'
import { LoadUnseen, SeeAll } from './unseen'

const idOf = (n: number) => String(n * 1_048_576)

const face = (extra: Partial<StoredFace> = {}): StoredFace => ({
  id: 'a:1',
  time: '09:00',
  preview: 'hi',
  unread: 12,
  receipt: 'none',
  history: 'Loaded',
  lines: Array.from({ length: 20 }, (_, index) => ({
    id: idOf(index + 1),
    text: `text ${index + 1}`,
    time: '09:00',
    mine: index === 4,
  })),
  ...extra,
})

const having = (extra: Partial<StoredFace>): Model =>
  UiStruct.evolve(initialModel, {
    starting: false,
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'a',
        title: 'Me',
        network: 'telegram',
        chats: [{ id: 'a:1', title: 'Group', kind: 'Group' }],
      },
    ],
    selectedAccountId: 'a',
    faces: [face(extra)],
  })

const quiet = Message.CompletedQuietly()

/** The thread shows its messages from `from` to `to`. */
const shows = (from: number, to: number, resting = true) =>
  Message.ScrolledThread({
    id: 'a:1',
    first: from,
    atEnd: to === 20,
    shown: { from: idOf(from), to: idOf(to) },
    resting,
  })

const marked = (s: Steps.Steps<typeof App>): number =>
  s.pending.filter(({ command }) => command.name === 'MarkRead').length

/** Every mark-read asked for is done. */
const settle = (s: Steps.Steps<typeof App>) => {
  while (marked(s) > 0) {
    s.resolve(MarkRead, quiet)
  }
}

test('the mentions are asked for before the chat is read, then gone through', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(having({ mentions: 2 })).send(Message.ClickedChat({ id: 'a:1' }))
    s.resolve(LoadBots, quiet)
    expect(marked(s)).toBe(0)
    s.keepPending(LoadUnseen).send(shows(12, 20))
    s.resolve(
      LoadUnseen,
      Message.LoadedUnseen({
        chatId: 'a:1',
        kind: 'mention',
        // The last one is on the screen as the chat opens.
        ids: [idOf(8), idOf(10), idOf(20)],
      }),
    )
    expect(Option.getOrThrow(s.model.unseen).mention).toEqual([
      idOf(8),
      idOf(10),
    ])
    settle(s)
    s.send(Message.ClickedUnseen({ kind: 'mention' }))
    expect(Option.getOrThrow(s.model.jump).messageId).toBe(idOf(8))
    settle(s)
    // Scrolled to, it needs no button.
    s.send(shows(9, 17))
    expect(Option.getOrThrow(s.model.unseen).mention).toEqual([])
    settle(s)
  }).pipe(Effect.scoped, Effect.runSync)
})

test.each(['before', 'after'])(
  'one in view as the chat opens is seen: told %s the thread says what it shows',
  order => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(having({ unread: 0, reactions: 2 })).send(
        Message.ClickedChat({ id: 'a:1' }),
      )
      s.resolve(LoadBots, quiet)
      const answer = Message.LoadedUnseen({
        chatId: 'a:1',
        kind: 'reaction',
        ids: [idOf(2), idOf(5)],
      })
      if (order === 'before') {
        s.resolve(LoadUnseen, answer)
        settle(s)
        s.send(shows(4, 20))
      } else {
        s.keepPending(LoadUnseen).send(shows(4, 20))
        s.resolve(LoadUnseen, answer)
      }
      expect(Option.getOrThrow(s.model.unseen).reaction).toEqual([idOf(2)])
      settle(s)
    }).pipe(Effect.scoped, Effect.runSync)
  },
)

test('while it scrolls, what passes is seen and the page keeps no place', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(having({ unread: 0, reactions: 1 })).send(
      Message.ClickedChat({ id: 'a:1' }),
    )
    s.resolve(LoadBots, quiet)
    s.keepPending(LoadUnseen)
      .send(shows(12, 20))
      .resolve(
        LoadUnseen,
        Message.LoadedUnseen({
          chatId: 'a:1',
          kind: 'reaction',
          ids: [idOf(5)],
        }),
      )
    settle(s)
    s.send(shows(4, 12, false))
    expect(Option.getOrThrow(s.model.unseen).reaction).toEqual([])
    expect(Option.getOrThrow(s.model.onScreen).from).toBe(idOf(12))
    settle(s)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a new reaction in the open chat gets a button, and all are seen at once', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(having({ unread: 0 })).send(Message.ClickedChat({ id: 'a:1' }))
    s.resolve(LoadBots, quiet)
    settle(s)
    s.send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [
          LiveEvent.Preview({ face: face({ lines: [], reactions: 1 }) }),
        ],
      }),
    ).resolve(
      LoadUnseen,
      Message.LoadedUnseen({ chatId: 'a:1', kind: 'reaction', ids: [idOf(5)] }),
    )
    expect(Option.getOrThrow(s.model.unseen).reaction).toEqual([idOf(5)])
    settle(s)
    s.send(Message.SawAllUnseen({ kind: 'reaction' })).resolve(SeeAll, quiet)
    expect(Option.getOrThrow(s.model.unseen).reaction).toEqual([])
    settle(s)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a chat without any is read as it opens', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(having({})).send(Message.ClickedChat({ id: 'a:1' }))
    s.resolve(LoadBots, quiet)
    expect(marked(s)).toBe(1)
    expect(Option.isNone(s.model.unseen)).toBe(true)
    settle(s)
  }).pipe(Effect.scoped, Effect.runSync)
})
