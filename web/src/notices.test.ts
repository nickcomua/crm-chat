import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { type ChatLine, LiveEvent, type StoredFace } from './chatFace'
// First of the app's: notices.ts and main.ts import each other.
import { App, Message, type Model, initialModel } from './main'
import { NotifyNew, faceOf, noticeOf, waiting } from './notices'

const face = (id: string, extra: Partial<StoredFace> = {}): StoredFace => ({
  id,
  time: '09:00',
  preview: '',
  unread: 0,
  receipt: 'none',
  lines: [],
  ...extra,
})

const model = UiStruct.evolve(initialModel, {
  starting: false,
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'whatsapp',
      chats: [
        { id: 'a:1', title: 'Ann', kind: 'Dialog' },
        { id: 'a:2', title: 'Friends', kind: 'Group' },
      ],
    },
  ],
  selectedAccountId: 'a',
  faces: [face('a:1', { unread: 2 }), face('a:2', { unread: 3, muted: true })],
  later: later => ({
    ...later,
    desktop: Option.some({
      closeToTray: true,
      openAtLogin: false,
      tray: true,
    }),
  }),
})

const line: ChatLine = {
  id: '5',
  text: 'hello there',
  time: '09:00',
  mine: false,
  date: 1_000,
  sender: { id: 'user:9', name: 'Bob' },
}

const muted = (on: boolean): Model =>
  UiStruct.evolve(model, {
    faces: [face('a:1'), face('a:2', { unread: 3, muted: on })],
  })

test('who and what a notification says', () => {
  expect(noticeOf(model, 'a', 'a:1', line)).toEqual({
    title: 'Ann',
    text: 'hello there',
    date: 1_000,
  })
  expect(noticeOf(muted(false), 'a', 'a:2', line)?.text).toBe(
    'Bob: hello there',
  )
  expect(
    noticeOf(
      UiStruct.evolve(model, {
        settings: settings => ({ ...settings, streamer: true }),
      }),
      'a',
      'a:1',
      line,
    )?.text,
  ).toBe('New message')
})

test('none for a muted chat, for own messages, or where they are off', () => {
  expect(noticeOf(muted(true), 'a', 'a:2', line)).toBeUndefined()
  expect(noticeOf(model, 'a', 'a:1', { ...line, mine: true })).toBeUndefined()
  const off = UiStruct.evolve(model, {
    settings: settings => ({ ...settings, notices: false }),
  })
  expect(noticeOf(off, 'a', 'a:1', line)).toBeUndefined()
  const browser = UiStruct.evolve(model, {
    later: later => ({ ...later, desktop: Option.none() }),
  })
  expect(noticeOf(browser, 'a', 'a:1', line)).toBeUndefined()
})

test('a notification has the photo of the chat, or its letter', () => {
  const withFace = (extra: Partial<StoredFace>, files: Model['files'] = {}) =>
    UiStruct.evolve(model, {
      faces: [face('a:1', extra), face('a:2')],
      files: () => files,
    })
  const letter = { kind: 'Dialog', photo: '' }
  const mini = 'data:image/jpeg;base64,bWluaQ=='
  expect(faceOf(model, 'a:1')).toEqual(letter)
  expect(faceOf(model, 'a:2')?.kind).toBe('Group')
  expect(faceOf(withFace({ photo: 7 }), 'a:1')).toEqual(letter)
  expect(faceOf(withFace({ photo: 7, mini: 'bWluaQ==' }), 'a:1')?.photo).toBe(
    mini,
  )
  expect(
    faceOf(withFace({ photo: 7 }, { 'a:7': 'blob:photo' }), 'a:1')?.photo,
  ).toBe('blob:photo')
  expect(
    faceOf(
      UiStruct.evolve(model, {
        settings: settings => ({ ...settings, streamer: true }),
      }),
      'a:1',
    ),
  ).toBeUndefined()
})

test('the icon counts what waits in the chats that notify', () => {
  expect(waiting(model)).toBe(2)
  expect(waiting(muted(false))).toBe(3)
})

test('a message of a chat not opened yet is told all the same', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(model).send(
      Message.ReceivedLive({
        accountId: 'a',
        events: [LiveEvent.NewLine({ chatId: 'a:1', line })],
      }),
    )
    s.resolve(NotifyNew, Message.CompletedQuietly())
  }).pipe(Effect.scoped, Effect.runSync)
})
