import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { LoadBots } from './botCalls'
import { type ChatLine, LiveEvent } from './chatFace'
import {
  App,
  LoadHistory,
  LoadPresence,
  MarkRead,
  Message,
  type Model,
  ResendMessage,
  SendMessage,
  initialModel,
} from './main'
import type { Network } from './networks'
import { routeLive } from './topics'

// What a network tells of a send, in every order a client may tell it.

const quiet = Message.CompletedQuietly()
const chat = 'me:1'

const on = (network: Network): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'me',
        title: 'Me',
        network,
        chats: [{ id: chat, title: 'Ann', kind: 'Dialog' }],
      },
    ],
    selectedAccountId: 'me',
  })

const mine = (id: string, more: Partial<ChatLine> = {}): ChatLine => ({
  id,
  text: 'hello',
  mine: true,
  time: '12:01',
  date: 100,
  ...more,
})

const live = (...events: ReadonlyArray<LiveEvent>) =>
  Message.ReceivedLive({ accountId: 'me', events })

const refused = { error: 'Too long', retry: true }

const linesOf = (model: Model, id = chat) =>
  model.faces.find(face => face.id === id)?.lines ?? []

const opened = (network: Network, lines: ReadonlyArray<ChatLine> = []) =>
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(on(network))
      .send(Message.ClickedChat({ id: chat }))
      .resolve(LoadPresence, quiet)
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: chat,
          lines: [...lines],
          oldestId: lines[0]?.id,
        }),
      )
    // Only Telegram has bots.
    if (network === 'telegram') {
      s.resolve(LoadBots, quiet)
    }
    return s
  })

test("a refusal that comes before the send's answer leaves one message, not sent", () => {
  Effect.gen(function* () {
    // Telegram gives a refused message another id; the others keep it.
    for (const [network, waiting, failed] of [
      ['telegram', '1048577', '1048578'],
      ['slack', 'local-1', 'local-1'],
    ] as const) {
      const s = yield* opened(network)
      s.send(Message.UpdatedDraft({ value: 'hello' }))
        .send(Message.ClickedSend())
        .keepPending(SendMessage)
        .send(
          live(
            LiveEvent.SendFailed({
              chatId: chat,
              oldId: waiting,
              line: mine(failed, { failed: refused }),
            }),
          ),
        )
        .resolve(
          SendMessage,
          Message.SentMessage({
            id: chat,
            line:
              network === 'telegram'
                ? mine(waiting, { sending: true })
                : mine(waiting, { failed: refused }),
          }),
        )
      expect(linesOf(s.model)).toMatchObject([{ id: failed, failed: refused }])
      expect(linesOf(s.model)[0]?.sending).toBeUndefined()
    }
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a refused message whose retry cannot be asked for is not sending for ever', () => {
  Effect.gen(function* () {
    const s = yield* opened('slack', [mine('local-1', { failed: refused })])
    s.send(
      Message.ClickedRetrySend({ chatId: chat, messageId: 'local-1' }),
    ).resolve(
      ResendMessage,
      Message.FailedRetrySend({
        chatId: chat,
        messageId: 'local-1',
        error: 'No network',
      }),
    )
    expect(linesOf(s.model)).toMatchObject([
      { id: 'local-1', failed: { error: 'No network', retry: true } },
    ])
    expect(linesOf(s.model)[0]?.sending).toBeUndefined()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('an answer started to a message on its way goes to the message sent', () => {
  Effect.gen(function* () {
    const s = yield* opened('telegram', [mine('1048577', { sending: true })])
    s.send(Message.ClickedReply({ chatId: chat, messageId: '1048577' })).send(
      live(
        LiveEvent.Sent({
          chatId: chat,
          oldId: '1048577',
          line: mine('2097152'),
        }),
      ),
    )
    expect(Option.getOrUndefined(s.model.reply)?.messageId).toBe('2097152')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a message sent from further up the thread is scrolled to', () => {
  Effect.gen(function* () {
    const s = yield* opened('slack')
    const { endNonce } = s.model
    s.send(Message.ScrolledThread({ id: chat, first: 0, atEnd: false }))
      .send(Message.UpdatedDraft({ value: 'hello' }))
      .send(Message.ClickedSend())
      .resolve(SendMessage, Message.SentMessage({ id: chat, line: mine('m1') }))
    expect(s.model.threadAtEnd).toBe(true)
    expect(s.model.endNonce).toBe(endNonce + 1)
  }).pipe(Effect.scoped, Effect.runSync)
})

test("the send's answer does not take back what the chat's row said since", () => {
  Effect.gen(function* () {
    const s = yield* opened('slack')
    const row = {
      id: chat,
      time: '12:01',
      date: 100,
      preview: 'hello',
      unread: 0,
      receipt: 'read' as const,
      lines: [],
    }
    s.send(Message.UpdatedDraft({ value: 'hello' }))
      .send(Message.ClickedSend())
      .keepPending(SendMessage)
      .send(live(LiveEvent.Preview({ face: row })))
      .resolve(SendMessage, Message.SentMessage({ id: chat, line: mine('m1') }))
    const face = s.model.faces.find(item => item.id === chat)
    expect(face?.receipt).toBe('read')
    expect(face?.lines.map(line => line.id)).toEqual(['m1'])
  }).pipe(Effect.scoped, Effect.runSync)
})

test('older pages keep coming where ids are numbers in no order', () => {
  Effect.gen(function* () {
    const theirs = (id: string, date: number): ChatLine => ({
      id,
      date,
      text: id,
      mine: false,
      time: '',
    })
    const s = yield* Story.make(App, {})
    s.given(on('messenger'))
      .send(Message.ClickedChat({ id: chat }))
      .resolve(LoadPresence, quiet)
      .keepPending(LoadHistory)
      // Comes while the newest page loads, its id below that page's.
      .send(live(LiveEvent.NewLine({ chatId: chat, line: theirs('12', 300) })))
      .resolve(MarkRead, quiet)
      .resolve(
        LoadHistory,
        Message.LoadedHistory({
          id: chat,
          lines: [theirs('500', 200)],
          oldestId: '500',
        }),
      )
      .resolve(MarkRead, quiet)
      .send(
        Message.LoadedHistory({
          id: chat,
          lines: [theirs('900', 100)],
          oldestId: '900',
          older: true,
        }),
      )
    expect(linesOf(s.model).map(line => line.id)).toEqual(['900', '500', '12'])
    expect(s.model.faces.find(face => face.id === chat)?.older).toBe('Idle')
  }).pipe(Effect.scoped, Effect.runSync)
})

test("a topic takes its message from Sent when that comes before the send's answer", () => {
  const topic = `${chat}~t1`
  const model = UiStruct.evolve(on('telegram'), {
    maybeOpenChatId: Option.some(topic),
    faces: [
      {
        id: topic,
        time: '',
        preview: '',
        unread: 0,
        receipt: 'none',
        lines: [],
        history: 'Loaded',
      },
    ],
  })
  const sent = LiveEvent.Sent({
    chatId: chat,
    oldId: '1048577',
    line: mine('2097152', { thread: 't1' }),
  })
  expect(
    routeLive(model, [sent]).filter(
      event => event._tag === 'Sent' && event.chatId === topic,
    ),
  ).toHaveLength(1)
})
