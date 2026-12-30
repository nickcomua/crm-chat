import * as Effect from 'effect/Effect'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { CallAccount } from './accountPanel'
import type { PushState } from './accountPanelSchema'
import { StoreSettings } from './commands'
import { SilenceAccounts } from './duplicates'
// main.ts first: the page's modules import each other.
import { App, Message, type Model, initialModel } from './main'


const NOW = Date.UTC(2026, 11, 30, 12)

const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    { id: 'gm', title: 'Me', network: 'googlemessages', chats: [] },
    { id: 'tg', title: 'Me', network: 'telegram', chats: [] },
  ],
  networks: ['telegram', 'googlemessages'],
  selectedAccountId: 'gm',
  connection: { gm: 'Ready', tg: 'Ready' },
  inApp: true,
  androidApp: true,
  now: NOW,
})

const opened = Message.ClickedAccountSettings({ accountId: 'gm' })
const answer = (value: PushState | null) =>
  Message.CompletedAccountCall({
    accountId: 'gm',
    command: 'push_state',
    value,
  })

const shown = (value: PushState | null, says: RegExp) =>
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(
      UiStruct.evolve(seeded, { settingsOpen: true, settingsTab: 'Home' }),
    )
      .send(opened)
      .resolve(CallAccount, answer(value))
    const page = yield* HtmlScene.make(App, {})
    page
      .given(s.model)
      .expect(HtmlLocator.role('dialog', { name: 'Settings' }))
      .toHaveText(says)
  }).pipe(Effect.scoped, Effect.runSync)

test('an account says whether its network has the address, and when a push came', () => {
  const at = NOW / 1000
  shown({ address: false }, /no address for notifications yet.*No push has/)
  shown({ address: true }, /is given this phone’s address when it connects/)
  shown(
    { address: true, refused: 'Google did not take the address (code 5)' },
    /did not take this phone’s address: Google did not.*code 5/,
  )
  shown(
    { address: true, given: at - 86_400 * 3, last: at },
    /Google Messages took this phone’s address: 27 Dec 2026, .*Last push: today at/,
  )
  shown(null, /Notifications on this phone/)
})

test('the notifications of one account are turned off alone, and on again', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const told = () =>
      s.pending
        .filter(({ command }) => command.name === 'SilenceAccounts')
        .map(({ command }) => command.args)
    s.given(seeded).send(Message.ToggledAccountNotices({ accountId: 'gm' }))
    expect(told()).toEqual([{ accountIds: ['gm'] }])
    s.resolve(SilenceAccounts, Message.CompletedQuietly()).resolve(
      StoreSettings,
      Message.CompletedQuietly(),
    )
    expect(s.model.settings.quietAccounts).toEqual(['gm'])
    // An account that is here twice is silent besides, and not instead.
    s.send(Message.ChangedExtras({ accountIds: ['tg'] }))
    expect(told()).toEqual([{ accountIds: ['gm', 'tg'] }])
    s.resolve(SilenceAccounts, Message.CompletedQuietly())
    s.send(Message.ToggledAccountNotices({ accountId: 'gm' }))
    expect(told()).toEqual([{ accountIds: [] }])
    s.resolve(SilenceAccounts, Message.CompletedQuietly()).resolve(
      StoreSettings,
      Message.CompletedQuietly(),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})

test('nothing of it shows on a computer', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(UiStruct.evolve(seeded, { androidApp: false })).send(opened)
    expect(s.pending).toEqual([])
  }).pipe(Effect.scoped, Effect.runSync)
})
