import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { ChangeChat } from './commands'
import { App, Message, type Model, backMessage, initialModel } from './main'
import { MuteFor } from './muteMenu'
import type { Network } from './networks'

const withB = (network: Network, muted = false): Model =>
  UiStruct.evolve(initialModel, {
    login: { _tag: 'Closed' },
    accounts: [
      {
        id: 'a',
        title: 'Me',
        network,
        chats: [{ id: 'a:b', title: 'B', kind: 'Dialog' }],
      },
    ],
    selectedAccountId: 'a',
    connection: { a: 'Ready' },
    faces: [
      {
        id: 'a:b',
        time: '09:00',
        preview: 'hi',
        unread: 0,
        receipt: 'none',
        lines: [],
        muted,
      },
    ],
    chatMenu: Option.some({ chatId: 'a:b', x: 10, y: 10 }),
  })

const entry = (name: string) => HtmlLocator.role('menuitem', { name })
const pending = (s: Story.Steps<typeof App>, name: string) =>
  s.pending
    .filter(({ command }) => command.name === name)
    .map(({ command }) => command.args)

test('Mute has behind it what the network can, and Notifications is gone', () => {
  const behind = (network: Network, muted: boolean) =>
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      const scene = s.given(withB(network, muted))
      scene.expect(entry('Notifications…')).toBeAbsent()
      scene.expect(entry('Unmute')).toBeAbsent()
      scene.click(entry('Mute'))
      scene.expect(entry('For an hour')).toExist()
      scene.expect(entry('Until…')).toExist()
      scene.expect(entry('Until unmuted')).toExist()
      const unmute = scene.expect(entry('Unmute'))
      if (muted) unmute.toExist()
      else unmute.toBeAbsent()
      const sounds = scene.expect(entry('Sounds'))
      if (network === 'discord') sounds.toExist()
      else sounds.toBeAbsent()
    }).pipe(Effect.scoped, Effect.runSync)
  behind('discord', false)
  behind('discord', true)
  behind('telegram', false)
  behind('whatsapp', true)
})

test('a network that only turns it off and on does so at once', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(withB('messenger'))
      .click(entry('Mute'))
      .resolve(ChangeChat, Message.CompletedQuietly())
      .expect(entry('Mute'))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a chat that is muted for good or not at all does so at once', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(
      UiStruct.evolve(withB('whatsapp'), {
        faces: faces => faces.map(face => ({ ...face, muteForGood: true })),
      }),
    )
      .click(entry('Mute'))
      .resolve(ChangeChat, Message.CompletedQuietly())
      .expect(entry('Mute'))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('for an hour: muted at once, and heard again when refused', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(withB('telegram')).send(Message.ClickedMuteMenu())
    const mute = Message.ChoseMuteFor({ chatId: 'a:b', seconds: 3600 })
    s.send(mute)
    expect(s.model).toMatchObject({
      muteMenuOpen: false,
      faces: [{ muted: true }],
    })
    expect(Option.isNone(s.model.chatMenu)).toBe(true)
    expect(pending(s, 'MuteFor')).toEqual([
      { accountId: 'a', chatId: 'a:b', seconds: 3600, was: false },
    ])
    s.resolve(
      MuteFor,
      Message.FailedChangeChat({
        chatId: 'a:b',
        change: 'Mute',
        error: 'Not now',
      }),
    )
    expect(s.model).toMatchObject({
      faces: [{ muted: false }],
      error: 'Not now',
    })
  }).pipe(Effect.scoped, Effect.runSync)
})

test('until a time: the picker says when, and Back shuts Mute first', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(withB('whatsapp'), {
        chatMenu: Option.none(),
        maybeOpenChatId: Option.some('a:b'),
        headerMenuOpen: true,
      }),
    ).send(Message.ClickedMuteMenu())
    expect(Option.getOrUndefined(backMessage(s.model))).toEqual(
      Message.ClickedMuteMenu(),
    )
    s.send(Message.ClickedMuteUntil({ chatId: 'a:b' }))
    expect(s.model).toMatchObject({
      headerMenuOpen: false,
      muteMenuOpen: false,
    })
    const inTwoHours = Math.floor(Date.now() / 1000) + 7200
    s.send(Message.ChoseLater({ at: inTwoHours }))
    const [asked] = pending(s, 'MuteFor')
    expect(asked).toMatchObject({ accountId: 'a', chatId: 'a:b' })
    const seconds = Number(Object(asked).seconds)
    expect(Math.abs(seconds - 7200)).toBeLessThan(5)
    expect(s.model.notice).toMatch(/^B is muted until /)
    s.resolve(MuteFor, Message.CompletedQuietly())
  }).pipe(Effect.scoped, Effect.runSync)
})
