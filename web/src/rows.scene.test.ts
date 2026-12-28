import * as Effect from 'effect/Effect'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { expect, test } from 'vitest'

import { App, initialModel } from './main'

const row = (id: string, extra: object = {}) => ({
  id,
  time: '12:00',
  preview: 'see you there',
  by: 'Ann',
  unread: 1,
  unreadAtLeast: true,
  receipt: 'none' as const,
  lines: [],
  forum: true,
  thread: 't4',
  threadName: 'general',
  ...extra,
})

const login = (id: string, handle: string) => ({
  id,
  title: 'Test',
  network: 'discord' as const,
  user: handle,
  handle,
  chats: [{ id: `${id}:30`, title: 'Club', kind: 'Group' as const }],
})

test('the same server in two accounts says whose each row is, and what is new', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(initialModel, {
        login: { _tag: 'Closed' },
        accounts: [login('one', '@first'), login('two', '@second')],
        selectedAccountId: 'one',
        faces: [row('one:30'), row('two:30', { muted: true })],
      }),
    )
    const list = HtmlLocator.role('region', { name: 'Chats' })
    for (const said of [
      /@first/,
      /@second/,
      // The channel, before anybody opened the server.
      /general · Ann: see you there/,
    ]) {
      s.expect(list).toHaveText(said)
    }
    // A name for who does not see the dots.
    expect(s.all(HtmlLocator.role('img', { name: 'Unread' })).length).toBe(2)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a row whose words are not known says what is known', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const said = { preview: '', by: undefined, unread: 0, unreadAtLeast: false }
    const chats = ['Club', 'Garden', 'Trip'].map((title, at) => ({
      id: `one:3${at}`,
      title,
      kind: 'Group' as const,
    }))
    s.given(
      UiStruct.evolve(initialModel, {
        login: { _tag: 'Closed' },
        accounts: [{ ...login('one', '@first'), chats }],
        selectedAccountId: 'one',
        faces: [
          row('one:30', said),
          row('one:31', { ...said, unread: 1, unreadAtLeast: true }),
          row('one:32', { ...said, forum: undefined, thread: undefined }),
        ],
      }),
    )
    const list = HtmlLocator.role('region', { name: 'Chats' })
    for (const line of [/# general/, /general · New messages/]) {
      s.expect(list).toHaveText(line)
    }
    s.expect(list).toHaveText(/Trip.*Earlier messages/s)
  }).pipe(Effect.scoped, Effect.runSync)
})
