import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import type { StoredFace } from './chatFace'
import { LogOut } from './commands'
import {
  RENEWED,
  SilenceAccounts,
  extraAccounts,
  shownAccounts,
} from './duplicates'
import { App, Message, type Model, Refresh, initialModel } from './main'
import { folderTabs } from './shellView'
import { settleStartLoads } from './startLoads'
import type { Account } from './telegram'

const account = (
  id: string,
  user: string,
  added: number,
  network: Account['network'] = 'telegram',
): Account => ({
  id,
  title: 'Ann',
  network,
  chats: [{ id: `${id}:1`, title: 'Boss', kind: 'Dialog' }],
  user,
  handle: `@${user}`,
  added,
})

const old = account('old', 'ann', 1)
const recent = account('recent', 'ann', 2)
const other = account('other', 'bob', 3)

const signedIn = (...accounts: ReadonlyArray<Account>): Model =>
  UiStruct.evolve(initialModel, {
    login: () => ({ _tag: 'Closed' as const }),
    accounts: () => accounts,
    selectedAccountId: () => accounts[0]?.id ?? '',
    inApp: () => true,
    networks: () => ['telegram', 'whatsapp', 'instagram'] as const,
    connection: () =>
      Object.fromEntries(accounts.map(({ id }) => [id, 'Ready' as const])),
  })

const rows = HtmlLocator.role('listitem')

const makeScene = () => HtmlScene.make(App, {})
const scene = (
  model: Model,
  run: (s: Effect.Success<ReturnType<typeof makeScene>>) => void,
) =>
  Effect.gen(function* () {
    const s = yield* makeScene()
    run(s.given(model))
  }).pipe(Effect.scoped, Effect.runSync)

const makeStory = () => Story.make(App, {})
const story = (
  model: Model,
  run: (s: Effect.Success<ReturnType<typeof makeStory>>) => void,
) =>
  Effect.gen(function* () {
    const s = yield* makeStory()
    run(s.given(model))
    // A sign-in starts the account's stories and people loads.
    settleStartLoads(s)
  }).pipe(Effect.scoped, Effect.runSync)

const shown = (model: Model) => shownAccounts(model).map(({ id }) => id)

test('of one user added twice, the account that works is used, else the newest', () => {
  expect(shown(signedIn(old, recent, other))).toEqual(['recent', 'other'])
  const model = signedIn(old, recent)
  expect(
    shown(
      UiStruct.evolve(model, {
        connection: () => ({
          old: 'Ready' as const,
          recent: 'LoggedOut' as const,
        }),
      }),
    ),
  ).toEqual(['old'])
  // Offline is not logged out: the list does not jump from one to the other.
  expect(
    shown(
      UiStruct.evolve(model, {
        connection: () => ({
          old: 'Ready' as const,
          recent: 'Connecting' as const,
        }),
      }),
    ),
  ).toEqual(['recent'])
})

test('different users, networks and unknown users are no duplicates', () => {
  const accounts = [
    old,
    other,
    account('wa', 'ann', 1, 'whatsapp'),
    account('x', '', 1),
    account('y', '', 2),
  ]
  expect(extraAccounts(signedIn(...accounts)).size).toBe(0)
  // Two users in one chat: both have it.
  scene(signedIn(old, other), s => s.expect(rows).toHaveCount(2))
})

test('an account added twice shows its chats and folders once', () => {
  const model = UiStruct.evolve(signedIn(old, recent), {
    folders: () => ({
      old: [{ id: 1, title: 'Family', icon: '' }],
      recent: [{ id: 1, title: 'Family', icon: '' }],
    }),
  })
  scene(model, s => s.expect(rows).toHaveCount(1))
  expect(
    folderTabs(model).filter(tab => tab.title.startsWith('Family')),
  ).toHaveLength(1)
})

test('the account manager marks the extra one and removes it once confirmed', () => {
  const button = (name: string) => HtmlLocator.role('button', { name })
  scene(signedIn(old, recent), s =>
    s
      .click(button('Menu'))
      .click(button('Accounts'))
      .expect(HtmlLocator.role('region', { name: 'Telegram' }))
      .toHaveText(/Added twice/)
      .click(button('Ann @ann, Telegram, added twice'))
      .click(button('Remove Ann @ann'))
      .expect(HtmlLocator.role('dialog', { name: 'Remove' }))
      .toHaveText(/was added twice/)
      .click(button('Remove'))
      .resolve(LogOut, Message.LoggedOut({ accountId: 'old' }))
      .expect(HtmlLocator.role('region', { name: 'Telegram' }))
      .toHaveText(/^(?!.*Added twice)/),
  )
})

test('logging in again renews the account in its place', () => {
  const face = (id: string, preview: string): StoredFace => ({
    id,
    time: '',
    preview,
    unread: 0,
    receipt: 'none',
    lines: [],
  })
  const model = UiStruct.evolve(signedIn(old, other), {
    login: () => ({ _tag: 'Choosing' as const }),
    connection: () => ({ old: 'LoggedOut' as const, other: 'Ready' as const }),
    trouble: () => ({ old: 'Logged out.' }),
    faces: () => [face('old:1', 'before'), face('other:1', 'theirs')],
    files: () => ({ 'old:5': 'blob:old', 'other:5': 'blob:other' }),
  })
  const live = (keys: ReadonlyArray<string>) =>
    keys.filter(key => key.startsWith('live'))
  story(model, s => {
    const before = live(s.subscriptions)
    s.send(
      Message.SucceededAuthenticate({
        result: {
          _tag: 'Authorized',
          account: { ...old, title: 'Ann B' },
          faces: [face('old:1', 'after')],
        },
        sourceId: '',
      }),
    ).resolve(
      Refresh,
      Message.SucceededRefresh({ account: { ...old, title: 'Ann B' } }),
    )
    expect(s.model.accounts.map(({ id, title }) => [id, title])).toEqual([
      ['old', 'Ann B'],
      ['other', 'Ann'],
    ])
    expect(s.model.notice).toBe(RENEWED)
    expect(s.model.login._tag).toBe('Closed')
    expect(s.model.connection).toEqual({ other: 'Ready' })
    expect(s.model.trouble).toEqual({})
    // A file's id is its session's own.
    expect(s.model.files).toEqual({ 'other:5': 'blob:other' })
    expect(s.model.faces.map(({ id, preview }) => [id, preview])).toEqual([
      ['other:1', 'theirs'],
      ['old:1', 'after'],
    ])
    // Its live poll starts anew; the other's goes on.
    const after = live(s.subscriptions)
    expect(after).toHaveLength(2)
    expect(after.filter(key => !before.includes(key))).toHaveLength(1)
  })
})

test('where the client could not keep the id, the new account takes the old one’s place', () => {
  const model = UiStruct.evolve(signedIn(old, other), {
    login: () => ({ _tag: 'Choosing' as const }),
    connection: () => ({ old: 'LoggedOut' as const, other: 'Ready' as const }),
    settings: settings => ({
      ...settings,
      ghostChats: ['old:1', 'other:1'],
    }),
  })
  story(model, s => {
    s.send(
      Message.SucceededAuthenticate({
        result: { _tag: 'Authorized', account: recent },
        sourceId: '',
      }),
    ).resolve(Refresh, Message.SucceededRefresh({ account: recent }))
    expect(s.model.accounts.map(({ id }) => id)).toEqual(['recent', 'other'])
    expect(s.model.settings.ghostChats).toEqual(['recent:1', 'other:1'])
    expect(Option.isNone(s.model.maybeOpenChatId)).toBe(true)
  })
})

test('another user is added beside the others', () => {
  story(
    UiStruct.evolve(signedIn(old), {
      login: () => ({ _tag: 'Choosing' as const }),
    }),
    s => {
      s.send(
        Message.SucceededAuthenticate({
          result: { _tag: 'Authorized', account: other },
          sourceId: '',
        }),
      ).resolve(Refresh, Message.SucceededRefresh({ account: other }))
      expect(s.model.accounts.map(({ id }) => id)).toEqual(['old', 'other'])
      expect(s.model.notice).toBe('')
    },
  )
})

test('the Android app is told which accounts notify nobody', () => {
  story(
    UiStruct.evolve(signedIn(old, recent), { androidApp: () => true }),
    s => {
      s.send(Message.ChangedExtras({ accountIds: ['old'] }))
      expect(s.pending.map(item => item.command.args)).toEqual([
        { accountIds: ['old'] },
      ])
      s.resolve(SilenceAccounts, Message.CompletedQuietly())
    },
  )
})
