import * as Effect from 'effect/Effect'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { expect, test } from 'vitest'

import { emptyListText, encryptedChat, troublesIn } from './accountTrouble'
import { App, type Model, initialModel } from './main'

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
      .expect(HtmlLocator.role('region', { name: 'Telegram chats' }))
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
