import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import type { StoredFace } from './chatFace'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
// main.ts first: the page's modules import each other.
import {
  App,
  BeginLogin,
  Message,
  type Model,
  SendMessage,
  initialModel,
} from './main'
import { RecordButton } from './recordButton'
import { AuthResult } from './telegram'
import { closedChat, takes, waitIn, waitLabel } from './writing'
import type { WriteRule } from './writingSchema'

const face = (over: Partial<StoredFace> & { id: string }): StoredFace => ({
  time: '',
  preview: 'Hi',
  unread: 0,
  receipt: 'none',
  lines: [],
  history: 'Loaded',
  ...over,
})

const opened = (id: string, over: Partial<StoredFace> = {}): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'a',
        title: 'Ann',
        network: 'telegram',
        chats: [
          { id: 'a:1', title: 'News', kind: 'Channel' },
          { id: 'a:2', title: 'Makers', kind: 'Group' },
          { id: 'a:3', title: 'Later', kind: 'Channel' },
        ],
      },
    ],
    faces: [face({ id: 'a:1' }), face({ id: 'a:2' })].map(known =>
      known.id === id ? { ...known, ...over } : known,
    ),
    selectedAccountId: 'a',
    connection: { a: 'Ready' },
    maybeOpenChatId: Option.some(id),
  })

const at = (): number => Math.floor(Date.now() / 1000)
const told = (chatId: string, rule: Partial<WriteRule>) =>
  Message.LoadedWriteRule({
    chatId,
    rule: { slow: 0, nextAt: 0, ...rule },
    now: at(),
  })

const field = HtmlLocator.role('textbox', { name: 'Message' })
const note = HtmlLocator.role('note')

test('a channel has the composer where the account may post, and else says why', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(opened('a:1'))
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expectMount(RecordButton({}))
      .expect(field)
      .toExist()
      .expect(note)
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(opened('a:1', { closed: 'AdminsOnly' }))
      .expectMount(SwipeGestures({ back: true, reply: false }))
      .expect(field)
      .toBeAbsent()
      .expect(note)
      .toHaveText('Only admins can write here')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a channel whose row has not come yet takes no posts', () => {
  expect(closedChat(opened('a:3'), 'a:3')).toBe('AdminsOnly')
  // A topic goes by its chat, and by its own rule.
  expect(closedChat(opened('a:2', { closed: 'Restricted' }), 'a:2~t5')).toBe(
    'Restricted',
  )
})

test('a reader of a channel writes in the comments under its posts', () => {
  const model = opened('a:1', { closed: 'AdminsOnly' })
  expect(closedChat(model, 'a:1')).toBe('AdminsOnly')
  expect(closedChat(model, 'a:1~c5')).toBeUndefined()
  expect(closedChat(opened('a:3'), 'a:3~c5')).toBeUndefined()
})

test('only the open chat takes a rule; a refused kind is said, not recorded', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(opened('a:2')).send(told('a:1', { closed: 'AdminsOnly' }))
    expect(closedChat(s.model, 'a:1')).toBeUndefined()
    s.send(told('a:2', { refused: ['Voice', 'Text'] }))
    expect(takes(s.model, 'a:2', 'Voice')).toBe(false)
    expect(takes(s.model, 'a:2', 'Photos')).toBe(true)
    s.send(Message.ClickedRecordVoice())
    expect(Option.isNone(s.model.recording)).toBe(true)
    expect(s.model.notice).toBe('Voice messages are not allowed here')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('slow mode keeps what is typed until the next message may go', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(opened('a:2')).send(told('a:2', { slow: 30, nextAt: at() + 30 }))
    s.send(Message.UpdatedDraft({ value: 'wait' })).send(Message.ClickedSend())
    expect(s.model.draft).toBe('wait')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a rule that comes after a message was sent counts slow mode from it', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(opened('a:2'))
      .send(Message.UpdatedDraft({ value: 'first' }))
      .send(Message.ClickedSend())
      .keepPending(SendMessage)
      .send(told('a:2', { slow: 30, nextAt: 0 }))
    expect(s.model.draft).toBe('')
    expect(waitIn(s.model, 'a:2')).toBeGreaterThan(28)
    s.resolve(
      SendMessage,
      Message.SentMessage({
        id: 'a:2',
        line: { id: '1', text: 'first', mine: true, time: '12:00', date: at() },
      }),
    )
    expect(waitIn(s.model, 'a:2')).toBeGreaterThan(28)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the wait counts down in the Send button’s place', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const now = at()
    s.given({
      ...opened('a:2'),
      writing: {
        chatId: 'a:2',
        rule: { slow: 90, nextAt: now + 65 },
        now,
        asked: 0,
      },
    })
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .expect(HtmlLocator.role('timer'))
      .toHaveText('1:05')
      .expect(HtmlLocator.role('button', { name: 'Attach' }))
      .toBeDisabled()
  }).pipe(Effect.scoped, Effect.runSync)
  expect([9, 65, 3600].map(waitLabel)).toEqual(['0:09', '1:05', '1:00:00'])
})

test('a logged out account has no composer and no SIM line, but the way back in', () => {
  const chat = opened('a:2', {
    carriage: 'Rcs',
    sim: { id: '1', name: 'Blue', number: '', rcs: true },
  })
  const again = HtmlLocator.role('button', { name: 'Log in again' })
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(chat, {
        connection: () => ({ a: 'LoggedOut' as const }),
      }),
    )
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expect(field)
      .toBeAbsent()
      .expect(note)
      .toHaveText(/^This account is logged out/)
      .expect(HtmlLocator.role('button', { name: /SIM card/ }))
      .toBeAbsent()
      // The login of this very network begins.
      .click(again)
      .resolve(
        BeginLogin,
        Message.SucceededAuthenticate({
          result: AuthResult.Qr({
            id: 'one',
            image: 'data:image/png;base64,AAAA',
          }),
          sourceId: '',
        }),
      )
      .expect(HtmlLocator.role('img', { name: 'Telegram login QR code' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})
