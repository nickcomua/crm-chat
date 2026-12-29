import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { afterEach, expect, test } from 'vitest'

import { ReadIncoming } from './incoming'
import { App, Message, type Model, backMessage, initialModel } from './main'
import { HandOver, OpenPhotoApp, TakePicked } from './photoApps'

const base: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  androidApp: true,
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [
        { id: 'a:1', title: 'Ann', kind: 'Dialog' },
        { id: 'a:2', title: 'Bob', kind: 'Dialog' },
      ],
    },
  ],
  selectedAccountId: 'a',
  maybeOpenChatId: Option.some('a:1'),
})

const photo = { name: '', mime: 'image/heic' }

const pick = (
  purpose: Parameters<typeof Message.GotPicked>[0]['purpose'],
  count = 1,
  model = base,
) => {
  const s = Story.start(App, {})
  s.given(model)
    .send(Message.PickedIn())
    .resolve(
      TakePicked,
      Message.GotPicked({
        id: '7',
        purpose,
        over: 0,
        refused: 0,
        files: Array.from({ length: count }, () => photo),
      }),
    )
  return s
}

const look = (index: number, state: 'Done' | 'Failed') =>
  Message.GotIncoming({
    id: '7',
    index,
    state,
    part: new Blob(['x']),
    quiet: 0,
  })

const pending = (s: ReturnType<typeof pick>, name: string) =>
  s.pending.filter(({ command }) => command.name === name)

afterEach(() => {
  Reflect.deleteProperty(globalThis, 'CrmAndroid')
})

test('the app is asked for several files in a chat, for one picture elsewhere', async () => {
  const asked: Array<ReadonlyArray<unknown>> = []
  Reflect.set(globalThis, 'CrmAndroid', {
    openPhotoApp: (...args: ReadonlyArray<unknown>) => {
      asked.push(args)
    },
  })
  const open = (purpose: Parameters<typeof OpenPhotoApp.make>[0]['purpose']) =>
    Effect.runPromise(OpenPhotoApp.make({ component: 'p/q', purpose }).effect)
  await open({ _tag: 'Message', chatId: 'a:1' })
  await open({ _tag: 'OwnPhoto' })
  expect(asked).toEqual([
    ['p/q', true, true, '{"_tag":"Message","chatId":"a:1"}'],
    ['p/q', false, false, '{"_tag":"OwnPhoto"}'],
  ])
})

test('picked photos go to the preview of their chat, in their order', () => {
  const s = pick({ _tag: 'Message', chatId: 'a:1' }, 2)
  s.resolve(ReadIncoming, look(0, 'Done')).resolve(
    ReadIncoming,
    look(1, 'Done'),
  )
  expect(Option.isNone(s.model.pickedIn)).toBe(true)
  expect(pending(s, HandOver.name)).toHaveLength(1)
})

test('after the page was loaded again the chat is opened first', () => {
  const s = pick({ _tag: 'Message', chatId: 'a:2' }, 1, {
    ...base,
    maybeOpenChatId: Option.none(),
  })
  s.resolve(ReadIncoming, look(0, 'Done'))
  expect(s.model.maybeOpenChatId).toEqual(Option.some('a:2'))
  // A chat that is gone meanwhile gets nothing, and no other chat does.
  const gone = pick({ _tag: 'Message', chatId: 'b:1' })
  gone.resolve(ReadIncoming, look(0, 'Done'))
  expect(pending(gone, HandOver.name)).toHaveLength(0)
})

test('one that cannot be fetched is said, tried again or left out', () => {
  const s = pick({ _tag: 'Message', chatId: 'a:1' }, 2)
  s.resolve(ReadIncoming, look(0, 'Done')).resolve(
    ReadIncoming,
    look(1, 'Failed'),
  )
  expect(pending(s, HandOver.name)).toHaveLength(0)
  s.send(Message.ClickedReadPickedAgain()).resolve(
    ReadIncoming,
    look(1, 'Failed'),
  )
  s.send(Message.ClickedWithoutUnread())
  expect(pending(s, HandOver.name)).toHaveLength(1)
})

test('Back gives a slow fetch up', () => {
  const s = pick({ _tag: 'OwnPhoto' })
  const back = Option.getOrThrow(backMessage(s.model))
  s.keepPending(ReadIncoming).send(back)
  expect(Option.isNone(s.model.pickedIn)).toBe(true)
  s.resolve(ReadIncoming, look(0, 'Done'))
  expect(pending(s, HandOver.name)).toHaveLength(0)
})
