// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { App, Message, type Model, initialModel } from './main'
import { FEATURES } from './networks'
import { ChangeRoom, noRooms } from './rooms'

const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'd',
      title: 'Me',
      network: 'discord',
      chats: [{ id: 'd:1', title: 'Den', kind: 'Group' }],
    },
  ],
  reportedFeatures: [{ network: 'discord', features: FEATURES }],
  selectedAccountId: 'd',
  connection: { d: 'Ready' },
})

const running = (owner: boolean): Model =>
  UiStruct.evolve(seeded, {
    rooms: {
      ...noRooms,
      access: Option.some({
        chatId: 'd:1',
        role: { _tag: 'Owner' as const },
        forum: { topics: true, links: true, delete: owner },
      }),
    },
  })

const calls = (s: Story.Steps<typeof App>) =>
  s.pending
    .filter(({ command }) => command.name === 'ChangeRoom')
    .map(({ command }) => command.args)

test('a server is made with its name, and none without', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded)
      .send(Message.OpenedRoom({ view: 'forum', chatId: '', accountId: 'd' }))
      .send(Message.SubmittedRoom())
    expect(calls(s)).toEqual([])
    s.send(Message.EditedRoomField({ name: 'title', value: 'Den' }))
    s.send(Message.SubmittedRoom())
    expect(calls(s)).toMatchObject([
      {
        accountId: 'd',
        calls: [{ command: 'new_forum', args: { title: 'Den' } }],
      },
    ])
    s.resolve(ChangeRoom, Message.FailedRoom({ error: 'A captcha' }))
    expect(Option.getOrThrow(s.model.rooms.panel)).toMatchObject({
      view: 'forum',
      note: 'A captcha',
    })
  }).pipe(Effect.scoped, Effect.runSync)
})

const asked = (owner: boolean): Model =>
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(running(owner)).send(
      Message.OpenedRoom({ view: 'dropForum', chatId: 'd:1' }),
    )
    return s.model
  }).pipe(Effect.scoped, Effect.runSync)

test('a server goes after a question that names it, and only by its owner', () =>
  Effect.gen(function* () {
    const panel = HtmlLocator.role('dialog', { name: 'Delete server' })
    const yes = HtmlLocator.role('button', { name: 'Delete server' })
    const mine = yield* HtmlScene.make(App, {})
    mine.given(asked(true))
    mine.expect(panel).toHaveText(/Delete Den with all its topics/)
    mine.expect(yes).toExist()
    const theirs = yield* HtmlScene.make(App, {})
    theirs.given(asked(false))
    theirs.expect(panel).toExist()
    theirs.expect(yes).toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync))
