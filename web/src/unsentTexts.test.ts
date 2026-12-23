import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { Story } from 'effect/ui/testing'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'

import type { ChatLine } from './chatFace'
import { App, SaveDraft, SendMessage, initialModel } from './main'
import { Message } from './message'
import type * as Telegram from './telegram'
import {
  FindUnsent,
  TEXTS_KEY,
  accountsWithTexts,
  alike,
  forgetTexts,
  forgetTextsOf,
  keepText,
  readTexts,
  unsentNotice,
} from './unsentTexts'

const { loadMessages, scheduledMessages } = vi.hoisted(() => ({
  loadMessages: vi.fn(),
  scheduledMessages: vi.fn(),
}))
vi.mock('./telegram', async importOriginal => ({
  ...(await importOriginal<typeof Telegram>()),
  loadMessages,
  scheduledMessages,
}))

const store = new Map<string, string>()

beforeEach(() => {
  store.clear()
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => void store.set(key, value),
    removeItem: (key: string) => void store.delete(key),
  })
})
afterEach(() => vi.unstubAllGlobals())

const mine = (text: string, date: number): ChatLine => ({
  id: `${text}-${date}`,
  text,
  date,
  mine: true,
  time: '',
})

test('a text is kept until it is answered for, and goes with its account', () => {
  const key = keepText({ accountId: 'a', chatId: 'a:1', text: 'hello' })
  keepText({ accountId: 'b', chatId: 'b:1', text: 'other' })
  expect(accountsWithTexts()).toEqual(['a', 'b'])
  forgetTexts([key])
  expect(readTexts().map(item => item.text)).toEqual(['other'])
  forgetTextsOf('b')
  expect(store.has(TEXTS_KEY)).toBe(false)
})

test('a text is known again as each network gives it back', () => {
  const lines = [
    mine('Hello, *Ann*', 1000),
    mine('Hello, Ann', 10),
    { ...mine('Hello, Ann', 1000), id: 'theirs', mine: false },
    mine('👍', 1000),
  ]
  // Not the one of long before, and not the other side's.
  expect(alike(lines, 'hello, ann ', 1000)).toBe(1)
  expect(alike(lines, '👍', 1000)).toBe(1)
  expect(alike(lines, '👎', 1000)).toBe(0)
})

test('the next start finds what went and brings back what did not', async () => {
  // As another run of the page kept them: this one is not sending them.
  const kept = (key: string, text: string, more: object = {}) => ({
    key,
    accountId: 'a',
    chatId: 'a:1',
    date: 1000,
    text,
    ...more,
  })
  const at = { schedule: { _tag: 'At', date: 9000 } }
  store.set(
    TEXTS_KEY,
    JSON.stringify([
      kept('1', 'went'),
      kept('2', 'ok', { before: 1 }),
      kept('3', 'ok', { before: 1 }),
      kept('4', 'waits', at),
      kept('5', 'lost', {
        ...at,
        replyTo: '7',
        answers: { quote: { text: 'part', position: 2 } },
      }),
      { ...kept('6', 'elsewhere'), accountId: 'b' },
    ]),
  )
  const wire = (id: string, text: string, more: object = {}) => ({
    id,
    text,
    outgoing: true,
    date: 1001,
    ...more,
  })
  // One "ok" was there before, one of the two since went.
  loadMessages.mockResolvedValue([
    wire('1', 'went'),
    wire('2', 'ok', { date: 999 }),
    wire('3', 'ok'),
  ])
  scheduledMessages.mockResolvedValue([
    wire('4', 'waits', { scheduled: at.schedule }),
    wire('5', 'lost', { scheduled: { _tag: 'At', date: 5000 } }),
  ])
  vi.useFakeTimers()
  try {
    const found = Effect.runPromise(FindUnsent.make({ accountId: 'a' }).effect)
    await vi.runAllTimersAsync()
    expect(await found).toEqual(
      Message.FoundUnsent({
        unsent: [
          { chatId: 'a:1', text: 'ok', scheduled: false, sure: true },
          {
            chatId: 'a:1',
            text: 'lost',
            replyTo: '7',
            answers: { quote: { text: 'part', position: 2 } },
            scheduled: true,
            sure: true,
          },
        ],
      }),
    )
  } finally {
    vi.useRealTimers()
  }
  expect(readTexts().map(item => item.key)).toEqual(['6'])
})

const model = {
  ...initialModel,
  selectedAccountId: 'a',
  accounts: [
    {
      id: 'a',
      network: 'telegram' as const,
      title: 'Me',
      chats: ['a:1', 'a:2'].map(id => ({
        id,
        title: id === 'a:1' ? 'Ann' : 'Bob',
        kind: 'Dialog' as const,
      })),
    },
  ],
  faces: ['a:1', 'a:2'].map(id => ({
    id,
    time: '',
    preview: '',
    unread: 0,
    receipt: 'none' as const,
    lines: [],
  })),
  maybeOpenChatId: Option.some('a:1'),
}

test('texts that did not go are back in their fields, and said', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given({ ...model, draft: 'since' }).send(
      Message.FoundUnsent({
        unsent: [
          { chatId: 'a:1', text: 'one', scheduled: false, sure: true },
          { chatId: 'a:1', text: 'two', scheduled: false, sure: true },
          { chatId: 'a:2', text: 'three', scheduled: true, sure: true },
        ],
      }),
    )
    expect(s.model.draft).toBe('one\ntwo\nsince')
    expect(s.model.faces[1]?.draft).toBe('three')
    expect(s.model.notice).toBe(
      'The app closed before your messages to Ann, Bob were sent. They are back in the message field.',
    )
    s.resolve(SaveDraft, Message.CompletedSaveDraft())
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a text that is also the draft kept for its chat comes back once', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const text = (chatId: string) => ({
      chatId,
      text: 'later',
      scheduled: true,
      sure: true,
    })
    s.given({
      ...model,
      draft: 'later',
      faces: model.faces.map(face =>
        face.id === 'a:2' ? { ...face, draft: 'later\nand more' } : face,
      ),
    }).send(Message.FoundUnsent({ unsent: [text('a:1'), text('a:2')] }))
    expect(s.model.draft).toBe('later')
    expect(s.model.faces[1]?.draft).toBe('later\nand more')
    for (const { command } of s.pending) {
      expect(command.name).toBe('SaveDraft')
      s.resolve(SaveDraft, Message.CompletedSaveDraft())
    }
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the page does not claim more than it could see', () => {
  const item = { chatId: 'a:1', text: 'x', scheduled: true, sure: true }
  expect(unsentNotice([item], () => 'Ann')).toMatch(
    /^The app closed before your message to Ann was scheduled\. It is back/,
  )
  expect(unsentNotice([{ ...item, sure: false }], () => 'Ann')).toMatch(
    /look whether it went/,
  )
  expect(unsentNotice([], () => 'Ann')).toBe('')
})

test('a send says how many like it the chat has already', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const now = Math.floor(Date.now() / 1000)
    s.given({
      ...model,
      draft: 'ok',
      faces: model.faces.map(face => ({ ...face, lines: [mine('ok', now)] })),
    }).send(Message.ClickedSend())
    expect(s.pending[0]?.command.args).toMatchObject({ text: 'ok', before: 1 })
    s.resolve(
      SendMessage,
      Message.SentMessage({ id: 'a:1', line: mine('ok', now + 1) }),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})
