import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { afterEach, expect, test } from 'vitest'

// main.ts first: the page's modules import each other.
import { App, Message, type Model, backMessage, initialModel } from './main'
import { TakeShared, sharedChats } from './shareIn'

const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  androidApp: true,
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [
        { id: 'a:1', title: 'Ann', kind: 'Dialog' },
        { id: 'a:2', title: 'News', kind: 'Channel' },
        { id: 'a:3', title: 'Notes', kind: 'Saved' },
      ],
    },
  ],
  selectedAccountId: 'a',
})

afterEach(() => {
  Reflect.deleteProperty(globalThis, 'CrmAndroid')
})

test('shared files are read part by part; one that cannot be read is counted', async () => {
  const parts: Record<number, Array<string>> = {
    0: [btoa('hel'), btoa('lo'), ''],
    1: ['!'],
  }
  Reflect.set(globalThis, 'CrmAndroid', {
    takeShared: () =>
      JSON.stringify({
        text: '',
        files: [
          { name: 'a.txt', mime: 'text/plain' },
          { name: 'b.txt', mime: 'text/plain' },
        ],
      }),
    readShared: (index: number) => parts[index]?.shift() ?? '!',
  })
  const answer = await Effect.runPromise(TakeShared.make().effect)
  expect(answer).toMatchObject({ _tag: 'GotShared', missing: 1 })
  if (answer?._tag === 'GotShared') {
    expect(answer.files.map(({ name }) => name)).toEqual(['a.txt'])
    expect(await answer.files[0]?.text()).toBe('hello')
  }
})

test('a shared text waits in the composer of the chat picked, unsent', () => {
  const s = Story.start(App, {})
  s.given(seeded)
    .send(Message.SharedIn())
    .resolve(
      TakeShared,
      Message.GotShared({ text: 'https://example.org', files: [], missing: 0 }),
    )
  expect(Option.isSome(backMessage(s.model))).toBe(true)
  expect(sharedChats(s.model, '').map(({ chat }) => chat.title)).toEqual([
    'Notes',
    'Ann',
  ])
  s.send(Message.ChoseSharedChat({ chatId: 'a:1' }))
  expect(s.model.maybeOpenChatId).toEqual(Option.some('a:1'))
  expect(s.model.draft).toBe('https://example.org')
  expect(Option.isNone(s.model.shared)).toBe(true)
  expect(
    s.pending.filter(({ command }) => command.name.startsWith('Send')),
  ).toEqual([])
})
