import * as Effect from 'effect/Effect'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import {
  chatOffline,
  connectionLine,
  emptyListText,
  encryptedChat,
  troublesIn,
} from './accountTrouble'
import { LiveEvent } from './chatFace'
import { OpenLink, TryAgain } from './commands'
import { App, type Model, initialModel } from './main'
import { Message } from './message'

const telegram = {
  id: 't',
  title: 'Me',
  network: 'telegram',
  chats: [{ id: 't:1', title: 'Ann', kind: 'Dialog' }],
} as const
const messenger = {
  id: 'f',
  title: 'Me there',
  network: 'messenger',
  chats: [],
} as const

const model: Model = UiStruct.evolve(initialModel, {
  login: () => ({ _tag: 'Closed' as const }),
  status: () => 'Ready' as const,
  accounts: () => [telegram, messenger],
  selectedAccountId: () => 't',
  connection: () => ({ t: 'Ready' as const, f: 'Ready' as const }),
  folder: () => 'n:messenger',
})

const failed: Model = UiStruct.evolve(model, {
  connection: () => ({ t: 'Ready' as const, f: 'WaitingForNetwork' as const }),
  trouble: () => ({ f: 'Messenger could not be reached (http).' }),
})

const shows = (shown: Model, text: RegExp) =>
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(shown)
      .expect(HtmlLocator.role('region', { name: 'Chats' }))
      .toHaveText(text)
  }).pipe(Effect.scoped, Effect.runSync)

test('an account that could not be loaded says why, selected or not', () => {
  shows(failed, /Messenger could not be reached \(http\)\./)
  shows(failed, /The chats could not be loaded\./)
  // Another network's tab is not about it; offline, the connection says so.
  expect(troublesIn(failed, 'telegram')).toEqual([])
  expect(
    troublesIn(
      UiStruct.evolve(failed, { browserOnline: () => false }),
      undefined,
    ),
  ).toEqual([])
})

test('an account its network paused offers the page, and to look again', () => {
  const page = 'https://www.facebook.com/checkpoint/1/'
  const quiet = Message.CompletedQuietly()
  const mine = UiStruct.evolve(model, { selectedAccountId: () => 'f' })
  const told = (shown: Model, events: ReadonlyArray<LiveEvent>) =>
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(shown).send(Message.ReceivedLive({ accountId: 'f', events }))
      return s.model
    }).pipe(Effect.scoped, Effect.runSync)
  const asked = told(mine, [
    LiveEvent.Trouble({ text: 'Confirm it first.', page }),
    LiveEvent.Connection({ state: 'ActionRequired' }),
  ])
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(asked)
      .expect(HtmlLocator.role('status', { name: 'Chats not loaded' }))
      .toHaveText(/Confirm it first\./)
      // The other account is connected; this one is named above.
      .expect(HtmlLocator.role('status', { name: 'Connection' }))
      .toBeAbsent()
      .click(HtmlLocator.role('button', { name: 'Open Messenger' }))
      .expectExact(OpenLink)
      .resolve(OpenLink, quiet)
      .click(HtmlLocator.role('button', { name: 'I’ve done it' }))
      .expectExact(TryAgain)
      .resolve(TryAgain, quiet)
  }).pipe(Effect.scoped, Effect.runSync)
  // With no other account, the connection's line is about this one.
  expect(connectionLine({ ...asked, accounts: [messenger] })).toEqual({
    text: 'Paused',
    ended: true,
  })
  // It is over: the page's address goes with the text.
  const over = told(asked, [LiveEvent.Trouble({ text: '' })])
  expect(over.actionPages).toEqual({})
  expect(
    troublesIn({ ...over, connection: { f: 'Ready' } }, undefined),
  ).toEqual([])
  // Offline, it still waits for the person.
  const paused = UiStruct.evolve(model, {
    connection: () => ({ f: 'ActionRequired' as const }),
    browserOnline: () => false,
  })
  expect(troublesIn(paused, 'messenger')).toEqual([
    {
      id: 'f',
      text: 'Messenger wants you to confirm something on its own site.',
      again: 'I’ve done it',
    },
  ])
  expect(troublesIn(failed, 'messenger')[0]?.again).toBe('Try again')
})

test('an account logged out behind the selected one is named', () => {
  const out = UiStruct.evolve(model, {
    connection: () => ({ t: 'Ready' as const, f: 'LoggedOut' as const }),
  })
  expect(troublesIn(out, undefined)).toEqual([
    {
      id: 'f',
      text: 'Messenger: Logged out. Log in again under Accounts in the menu.',
    },
  ])
})

test('an empty list says what it is waiting for, or that there is nothing', () => {
  shows(model, /Messenger has no chats in this account’s inbox/)
  const at = (state: 'Connecting' | 'WaitingForNetwork') =>
    emptyListText(
      UiStruct.evolve(model, { connection: () => ({ f: state }) }),
      'messenger',
    )
  expect(at('Connecting')).toBe('Loading chats…')
  expect(at('WaitingForNetwork')).toMatch(/once the account is connected/)
  expect(emptyListText(model, undefined)).toBe('No chats')
})

test('Messenger’s encrypted chats are told by their ids', () => {
  expect(encryptedChat(model, 'f:e:7')).toBe('Dialog')
  expect(encryptedChat(model, 'f:eg:7')).toBe('Group')
  expect(encryptedChat(model, 'f:m:7')).toBeUndefined()
  expect(encryptedChat(model, 't:e:7')).toBeUndefined()
})

test('a ban for a while says its end, also for the selected account', () => {
  const text = 'WhatsApp banned this account until 3 March, 10:00.'
  const banned = UiStruct.evolve(model, {
    connection: () => ({ t: 'Banned' as const, f: 'Ready' as const }),
    trouble: () => ({ t: text }),
  })
  expect(troublesIn(banned, undefined)).toEqual([{ id: 't', text }])
})

test('an open chat says that its own account has no network', () => {
  const at = (connection: Model['connection'], browserOnline = true) =>
    chatOffline(
      UiStruct.evolve(initialModel, {
        accounts: [
          {
            id: 'a',
            title: 'Me',
            network: 'telegram',
            chats: [{ id: 'a:1', title: 'Bob', kind: 'Dialog' }],
          },
        ],
        connection,
        browserOnline,
      }),
      'a:1',
    )
  expect(at({ a: 'WaitingForNetwork' })).toBe('Waiting for network…')
  expect(at({ a: 'Connecting' })).toBe('Connecting…')
  expect(at({ a: 'Ready' }, false)).toBe('Waiting for network…')
  expect(at({ a: 'Ready', b: 'WaitingForNetwork' })).toBe('')
  // Nothing is on its way there; the list says what is wrong.
  expect(at({ a: 'LoggedOut' }, false)).toBe('')
  expect(at({ a: 'ActionRequired' }, false)).toBe('')
  expect(at({})).toBe('')
})
