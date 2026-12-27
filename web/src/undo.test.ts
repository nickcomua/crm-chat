/** What a chat list's row can take back, by its user or by the network's no. */
// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import type { ChatChange } from './chatChange'
import type { StoredFace } from './chatFace'
import { ChangeChat } from './commands'
import { App, Message, type Model, initialModel } from './main'

const face = (id: string, extra: Partial<StoredFace> = {}): StoredFace => ({
  id,
  order: '20',
  time: '12:00',
  preview: 'hello',
  unread: 0,
  receipt: 'none',
  lines: [],
  ...extra,
})

const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [
        { id: 'a:1', title: 'Bob', kind: 'Dialog' },
        { id: 'a:2', title: 'Team', kind: 'Group' },
      ],
    },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
  faces: [face('a:1', { pinned: true }), face('a:2')],
})

const faceOf = (model: Model, id: string) =>
  model.faces.find(one => one.id === id)

const change = (what: ChatChange) =>
  ChangeChat.make({
    accountId: 'a',
    chatId: 'a:1',
    change: what,
    archived: false,
  })

const undo = HtmlLocator.role('button', { name: 'Undo' })

test('Undo brings an archived chat back, with its pin', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded).send(
      Message.ClickedArchiveChat({ chatId: 'a:1', archived: true }),
    )
    expect(faceOf(s.model, 'a:1')).toMatchObject({
      archived: true,
      pinned: false,
    })
    const scene = yield* HtmlScene.make(App, {})
    scene.given(s.model).expect(undo).toExist()
    s.resolve(change('Archive'), Message.CompletedQuietly())
    s.send(Message.ClickedUndo())
    expect(faceOf(s.model, 'a:1')).toMatchObject({
      archived: false,
      pinned: true,
    })
    expect(s.model.notice).toBe('')
    s.resolve(ChangeChat, Message.CompletedQuietly())
  }).pipe(Effect.scoped, Effect.runSync)
})

test('what the network refused is shown as it was, and there is no Undo', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded)
      .send(Message.ClickedArchiveChat({ chatId: 'a:1', archived: true }))
      .resolve(
        ChangeChat,
        Message.FailedChangeChat({
          chatId: 'a:1',
          change: 'Archive',
          error: 'No.',
        }),
      )
    expect(faceOf(s.model, 'a:1')).toMatchObject({
      archived: false,
      pinned: true,
    })
    expect(s.model.error).toBe('No.')
    expect(s.model.notice).toBe('')
    expect(Option.isNone(s.model.undo)).toBe(true)
    s.send(Message.DismissedError())
    expect(s.model.error).toBe('')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a row asks before it deletes its chat, which need not be open', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded).send(Message.ClickedDeleteListed({ chatId: 'a:2' }))
    expect(s.model.deletingChat).toEqual(
      Option.some({ chatId: 'a:2', revoke: false }),
    )
    const scene = yield* HtmlScene.make(App, {})
    scene
      .given(s.model)
      .expect(HtmlLocator.role('dialog', { name: 'Leave group' }))
      .toExist()
  }).pipe(Effect.scoped, Effect.runSync)
})
