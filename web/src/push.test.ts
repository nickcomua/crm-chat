import * as Effect from 'effect/Effect'
import { UiStruct } from 'effect/ui'
import { Story } from 'effect/ui/testing'
import { afterEach, describe, expect, test } from 'vitest'

import { LoadBots } from './botCalls'
import {
  CloseChatNotifications,
  DisablePush,
  EnablePush,
  RegisterPush,
  StoreSettings,
  TakeNotifiedChat,
} from './commands'
import {
  App,
  BeginLogin,
  LoadHistory,
  LoadPresence,
  Message,
  type Model,
  Refresh,
  Restore,
  initialModel,
} from './main'
import { settleStartLoads } from './startLoads'
import type { Account } from './telegram'

// The page's side of Web Push in the browser (docs/plans/web-push.md):
// what it asks the browser and the network to do, as Commands.

const quiet = Message.CompletedQuietly()

const ann: Account = {
  id: 'ann',
  title: 'Ann',
  network: 'telegram',
  chats: [{ id: 'ann:7', title: 'Bob', kind: 'Dialog' }],
}
const bea: Account = {
  id: 'bea',
  title: 'Bea',
  network: 'telegram',
  chats: [{ id: 'bea:9', title: 'Cy', kind: 'Group' }],
}

const signedIn = (notify: boolean): Model =>
  UiStruct.evolve(initialModel, {
    login: () => ({ _tag: 'Closed' as const }),
    accounts: () => [ann, bea],
    selectedAccountId: () => ann.id,
    settings: settings => ({ ...settings, notify }),
  })

type Pending = {
  readonly pending: ReadonlyArray<{
    readonly command: { readonly name: string; readonly args: unknown }
  }>
}

const argsOf = (s: Pending, name: string) =>
  s.pending
    .filter(item => item.command.name === name)
    .map(item => Object(item.command.args))

const stored = (s: Pending) =>
  argsOf(s, 'StoreSettings').map(({ json }) => JSON.parse(String(json)))

afterEach(() => {
  localStorage.clear()
})

describe('the Notifications switch', () => {
  test('on: asks the browser, and keeps the setting once allowed', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(signedIn(false)).send(Message.ToggledNotifications())
      expect(argsOf(s, 'EnablePush')).toEqual([{ accountIds: ['ann', 'bea'] }])
      expect(stored(s)).toEqual([])
      s.resolve(EnablePush, Message.EnabledNotifications())
      expect(s.model.settings.notify).toBe(true)
      expect(stored(s)).toEqual([expect.objectContaining({ notify: true })])
      s.resolve(StoreSettings, quiet)
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('refused: says why and stays off', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(signedIn(false))
        .send(Message.ToggledNotifications())
        .resolve(
          EnablePush,
          Message.FailedNotifications({ error: 'Notifications are blocked' }),
        )
      expect(s.model.settings.notify).not.toBe(true)
      expect(s.model.notice).toBe('Notifications are blocked')
      expect(stored(s)).toEqual([])
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test("off: every account's subscription goes", () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(signedIn(true)).send(Message.ToggledNotifications())
      expect(s.model.settings.notify).toBe(false)
      expect(argsOf(s, 'DisablePush')).toEqual([{ accountIds: ['ann', 'bea'] }])
      s.resolve(DisablePush, quiet).resolve(StoreSettings, quiet)
    }).pipe(Effect.scoped, Effect.runSync)
  })
})

describe('while notifications are on', () => {
  test('the saved accounts are registered at start', () => {
    localStorage.setItem(
      'crm-chat.settings',
      JSON.stringify({
        ghost: false,
        ghostChats: [],
        streamer: false,
        notify: true,
      }),
    )
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.resolve(Restore, Message.CompletedRestore({ accounts: [ann, bea] }))
      expect(argsOf(s, 'RegisterPush')).toEqual([
        { accountIds: ['ann', 'bea'] },
      ])
      s.resolve(TakeNotifiedChat, quiet).resolve(RegisterPush, quiet)
      settleStartLoads(s)
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('nothing is registered at start while they are off', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.resolve(Restore, Message.CompletedRestore({ accounts: [ann] }))
      expect(argsOf(s, 'RegisterPush')).toEqual([])
      s.resolve(TakeNotifiedChat, quiet)
      settleStartLoads(s)
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('a new login is registered', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(
        UiStruct.evolve(signedIn(true), {
          accounts: () => [ann],
        }),
      )
        .send(Message.ClickedAddAccount())
        .send(Message.ClickedNetwork({ network: 'telegram' }))
        .resolve(
          BeginLogin,
          Message.SucceededAuthenticate({
            result: {
              _tag: 'Authorized',
              account: bea,
            },
            sourceId: '',
          }),
        )
      expect(argsOf(s, 'RegisterPush')).toEqual([{ accountIds: ['bea'] }])
      s.resolve(Refresh, Message.FailedRefresh()).resolve(RegisterPush, quiet)
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('opening a chat takes its notification down', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(signedIn(true)).send(Message.ClickedChat({ id: 'ann:7' }))
      expect(argsOf(s, 'CloseChatNotifications')).toEqual([
        { accountId: 'ann', chatId: 'ann:7' },
      ])
      s.resolve(CloseChatNotifications, quiet)
        .resolve(LoadPresence, quiet)
        .resolve(LoadBots, Message.CompletedQuietly())
        .resolve(LoadHistory, Message.FailedHistory({ id: 'ann:7' }))
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test('with them off, opening a chat leaves notifications alone', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(signedIn(false)).send(Message.ClickedChat({ id: 'ann:7' }))
      expect(argsOf(s, 'CloseChatNotifications')).toEqual([])
      s.resolve(LoadPresence, quiet).resolve(LoadBots, Message.CompletedQuietly()).resolve(
        LoadHistory,
        Message.FailedHistory({ id: 'ann:7' }),
      )
    }).pipe(Effect.scoped, Effect.runSync)
  })
})

describe('a clicked notification', () => {
  test('opens its chat once the page takes it', () => {
    Effect.gen(function* () {
      const s = yield* Story.make(App, {})
      s.given(signedIn(true))
        .send(Message.NotifiedChat())
        .resolve(TakeNotifiedChat, Message.ClickedChat({ id: 'ann:7' }))
      expect(s.model.maybeOpenChatId).toEqual(
        expect.objectContaining({ value: 'ann:7' }),
      )
      s.resolve(CloseChatNotifications, quiet)
        .resolve(LoadPresence, quiet)
        .resolve(LoadBots, Message.CompletedQuietly())
        .resolve(LoadHistory, Message.FailedHistory({ id: 'ann:7' }))
    }).pipe(Effect.scoped, Effect.runSync)
  })
})
