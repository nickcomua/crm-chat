import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { StoreSettings } from './commands'
import { App, Message, type Model, initialModel } from './main'
import { shareTargets } from './shareTargets'

const chat = (id: string, title: string) =>
  ({ id, title, kind: 'Dialog' }) as const

type Face = Model['faces'][number]

const face = (id: string, date: number, more: Partial<Face> = {}): Face => ({
  id,
  time: '',
  preview: '',
  unread: 0,
  receipt: 'none',
  lines: [],
  kind: 'Dialog',
  date,
  order: String(date),
  ...more,
})

const faces = (list: ReadonlyArray<Face>): Model['faces'] => [...list]

const base: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  androidApp: true,
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [chat('a:1', 'Ann'), chat('a:2', 'Bob'), chat('a:3', 'Cat')],
    },
  ],
  faces: () =>
    faces([
      face('a:1', 10, { pinned: true }),
      face('a:2', 30),
      face('a:3', 20),
    ]),
  selectedAccountId: 'a',
})

const shown = (model: Model) =>
  shareTargets(model).map(({ chat: { id } }) => id)

const withMode = (
  mode: 'Off' | 'Recent' | 'Pinned' | 'Chosen',
  chosen: ReadonlyArray<string> = [],
): Model => ({
  ...base,
  settings: { ...base.settings, shareChats: { mode, chosen } },
})

test('the share menu has the recent chats unless told otherwise', () => {
  expect(shown(base)).toEqual(['a:2', 'a:3', 'a:1'])
  expect(shown(withMode('Pinned'))).toEqual(['a:1'])
  expect(shown(withMode('Chosen', ['a:3', 'gone', 'a:1']))).toEqual([
    'a:3',
    'a:1',
  ])
  expect(shown(withMode('Off'))).toEqual([])
})

test('an archived, closed or put off chat, or one of a removed account, is not there', () => {
  const changed = (more: Partial<Face>): Model => ({
    ...withMode('Chosen', ['a:1', 'a:2']),
    faces: faces([face('a:1', 10, more), face('a:2', 30)]),
  })
  expect(shown(changed({}))).toEqual(['a:1', 'a:2'])
  expect(shown(changed({ archived: true }))).toEqual(['a:2'])
  expect(shown(changed({ closed: 'NotMember' }))).toEqual(['a:2'])
  expect(
    shown({
      ...changed({}),
      later: {
        ...base.later,
        snoozes: [{ account: 'a', chatId: 'a:1', title: 'Ann', newest: 0 }],
      },
    }),
  ).toEqual(['a:2'])
  expect(shown({ ...base, accounts: [] })).toEqual([])
})

test('nothing is told while streamer mode or a lock hides names', () => {
  expect(
    shown({ ...base, settings: { ...base.settings, streamer: true } }),
  ).toEqual([])
  expect(
    shown({ ...base, appLock: { ...base.appLock, broken: true } }),
  ).toEqual([])
})

test('chats are chosen, put in order and left out', () => {
  const s = Story.start(App, {})
  s.given(base).send(Message.ChoseShareMode({ mode: 'Chosen' }))
  expect(Option.isSome(s.model.shareChatsQuery)).toBe(true)
  const send = (message: Message) => s.keepPending(StoreSettings).send(message)
  send(Message.ToggledShareChat({ chatId: 'a:1' }))
  send(Message.ToggledShareChat({ chatId: 'a:2' }))
  send(Message.ToggledShareChat({ chatId: 'a:3' }))
  send(Message.MovedShareChatUp({ chatId: 'a:3' }))
  send(Message.MovedShareChatUp({ chatId: 'a:1' }))
  expect(shown(s.model)).toEqual(['a:1', 'a:3', 'a:2'])
  send(Message.ToggledShareChat({ chatId: 'a:3' }))
  expect(shown(s.model)).toEqual(['a:1', 'a:2'])
})
