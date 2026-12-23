import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import type { ChatLine } from './chatFace'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, SendMessage, initialModel } from './main'
import { partAt, partOf, replyArgs, replyCommands } from './replying'

const line = (id: string, text: string): ChatLine => ({
  id,
  text,
  time: '12:00',
  mine: false,
  date: 1_700_000_000 + Number(id),
})

const face = (id: string, lines: ReadonlyArray<ChatLine>) => ({
  id,
  time: '12:00',
  preview: '',
  unread: 0,
  receipt: 'none' as const,
  lines,
  history: 'Loaded' as const,
})

const open: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram' as const,
      chats: [
        { id: 'a:1', title: 'Ann', kind: 'Dialog' as const },
        { id: 'a:2', title: 'Team', kind: 'Group' as const },
      ],
    },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready' as const },
  faces: [
    face('a:1', [line('7', 'Tea or coffee tonight?')]),
    face('a:2', [line('9', 'Hello all')]),
  ],
  maybeOpenChatId: Option.some('a:1'),
})

const coffee = { text: 'coffee', position: 7 }

test('a chosen part is found in the message, without the spaces around it', () => {
  expect(partOf('Tea or coffee tonight?', ' coffee ')).toEqual(coffee)
  expect(partOf('Tea', '12:00 Tea')).toBeUndefined()
  expect(partOf('Tea', ' ')).toBeUndefined()
  expect(partAt('Tea or coffee tonight?', 6, 14)).toEqual(coffee)
  expect(partAt('Tea', 1, 1)).toEqual({ text: '', position: 1 })
})

test('a part chosen in the message is answered at once, and goes with the text', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const at = { chatId: 'a:1', messageId: '7' }
    s.given(open)
      .send(Message.ClickedReplyPart(at))
      .resolve(
        replyCommands.FindChosenPart,
        Message.FoundChosenPart({ ...at, text: 'coffee' }),
      )
    expect(Option.isNone(s.model.replyDialog)).toBe(true)
    expect(replyArgs(s.model, 'a:1')).toEqual({
      replyTo: '7',
      options: { quote: coffee },
    })
    s.send(Message.UpdatedDraft({ value: 'That one' }))
    s.send(Message.ClickedSend())
    expect(
      s.pending.find(item => item.command.name === 'SendMessage')?.command.args,
    ).toMatchObject({ replyTo: '7', options: { quote: coffee } })
    // It failed: what was answered is back with the text.
    s.resolve(
      SendMessage,
      Message.FailedSend({
        id: 'a:1',
        text: 'That one',
        error: 'No connection',
        replyTo: '7',
        options: { quote: coffee },
      }),
    )
    expect(Option.getOrThrow(s.model.reply)).toEqual({ ...at, quote: coffee })
  }).pipe(Effect.scoped, Effect.runSync)
})

test('with nothing chosen the dialog asks, and nothing chosen there is the whole message', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const at = { chatId: 'a:1', messageId: '7' }
    s.given(open)
      .send(Message.ClickedReplyPart(at))
      .resolve(
        replyCommands.FindChosenPart,
        Message.FoundChosenPart({ ...at, text: '' }),
      )
    expect(Option.getOrThrow(s.model.replyDialog).step).toBe('Part')
    s.send(Message.ClickedUsePart()).resolve(
      replyCommands.ReadPart,
      Message.ChosePart({ quote: { text: '', position: 0 } }),
    )
    expect(Option.isNone(s.model.replyDialog)).toBe(true)
    expect(replyArgs(s.model, 'a:1')).toEqual({ replyTo: '7' })
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a message is answered in another chat, which opens', () => {
  const answering: Model = {
    ...open,
    reply: Option.some({ chatId: 'a:1', messageId: '7' }),
    replyDialog: Option.some({ step: 'Chats' as const, query: '' }),
    fixturePreview: true,
  }
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(answering).send(Message.ChoseReplyChat({ chatId: 'a:2' }))
    expect(Option.getOrThrow(s.model.maybeOpenChatId)).toBe('a:2')
    expect(replyArgs(s.model, 'a:2')).toEqual({
      replyTo: '7',
      options: { replyChat: 'a:1' },
    })
    // Back in its own chat it is a plain answer.
    s.send(Message.ChoseReplyChat({ chatId: 'a:1' }))
    expect(replyArgs(s.model, 'a:1')).toEqual({ replyTo: '7' })
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a quote of a message that is not to be seen from here says so', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(open).send(Message.ClickedQuote({ chatId: 'a:1', messageId: '' }))
    expect(s.model.notice).toBe('This message cannot be opened from here')
  }).pipe(Effect.scoped, Effect.runSync)
})
