import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import type { StoredFace } from './chatFace'
import { LogOut, OpenLink, SearchTelegram } from './commands'
import { OpenNetworkLink } from './join'
import { LinkTarget } from './joinLink'
import {
  App,
  BeginNetworkLogin,
  LoadHistory,
  LoadPresence,
  Message,
  type Model,
  Refresh,
  backMessage,
  initialModel,
} from './main'
import { folderTabs } from './shellView'
import type { Account } from './telegram'

const quiet = Message.CompletedQuietly()

const account = (
  id: string,
  title: string,
  network: Account['network'],
  chats: Account['chats'] = [],
): Account => ({ id, title, network, chats })

const ann = account('t1', 'Ann', 'telegram', [
  { id: 't1:1', title: 'Boss', kind: 'Dialog' },
])
const work = account('t2', 'Work', 'telegram', [
  { id: 't2:1', title: 'Client', kind: 'Dialog' },
  { id: 't2:9', title: 'Saved Messages', kind: 'Saved' },
])
const phone = account('wa', 'Ann', 'whatsapp', [
  { id: 'wa:1', title: 'Mum', kind: 'Dialog' },
])
const insta = account('ig', 'ann.pics', 'instagram')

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
  }).pipe(Effect.scoped, Effect.runSync)

const button = (name: string) => HtmlLocator.role('button', { name })

test('Accounts lists every account by its network, with its state', () => {
  const model = UiStruct.evolve(signedIn(ann, work, phone, insta), {
    connection: () => ({
      t1: 'Ready' as const,
      t2: 'Connecting' as const,
      wa: 'LoggedOut' as const,
      ig: 'Ready' as const,
    }),
    trouble: () => ({ ig: 'Instagram could not be reached (http).' }),
  })
  scene(model, s =>
    s
      .click(button('Menu'))
      .click(button('Accounts'))
      .expect(HtmlLocator.role('region', { name: 'Telegram' }))
      .toHaveText(/Ann.*Connected.*Work.*Connecting…/)
      .expect(HtmlLocator.role('region', { name: 'WhatsApp' }))
      .toHaveText(/Ann.*Logged out/)
      .expect(HtmlLocator.role('region', { name: 'Instagram' }))
      .toHaveText(/ann\.pics.*could not be reached/)
      .expect(button('Add account'))
      .toExist(),
  )
})

test('Log in again shows for an account its network logged out, and begins its login', () => {
  const out = UiStruct.evolve(signedIn(ann, phone), {
    connection: () => ({ t1: 'Ready' as const, wa: 'LoggedOut' as const }),
  })
  scene(signedIn(ann, phone), s =>
    s
      .click(button('Menu'))
      .click(button('Accounts'))
      .expect(button('Log in again'))
      .toBeAbsent(),
  )
  scene(out, s =>
    s
      .click(button('Menu'))
      .click(button('Accounts'))
      .click(button('Log in again'))
      .expect(HtmlLocator.role('dialog', { name: 'Settings' }))
      .toBeAbsent()
      .resolve(
        BeginNetworkLogin,
        Message.FailedAuthenticate({ error: 'offline', sourceId: '' }),
      ),
  )
})

test('Log in again says which account it is for, also when tried once more', () => {
  const failed = Message.FailedAuthenticate({ error: 'offline', sourceId: '' })
  story(signedIn(ann, insta), s => {
    const begun = () =>
      s.pending.map(({ command }) => [command.name, command.args])
    const forInsta = { network: 'instagram', again: 'ig' }
    s.send(Message.ClickedAccountLogin({ accountId: 'ig' }))
    expect(begun()).toEqual([['BeginNetworkLogin', forInsta]])
    s.resolve(BeginNetworkLogin, failed)
    s.send(Message.ClickedNetwork({ network: 'instagram' }))
    expect(begun()).toEqual([['BeginNetworkLogin', forInsta]])
    s.resolve(BeginNetworkLogin, failed)
    // Add account is for anybody.
    s.send(Message.ClickedCancel())
    s.send(Message.ClickedAddAccount())
    s.send(Message.ClickedNetwork({ network: 'instagram' }))
    expect(begun()).toEqual([['BeginNetworkLogin', { network: 'instagram' }]])
    s.resolve(BeginNetworkLogin, failed)
  })
})

test('logging out asks about the account of the row, not the open chat’s', () => {
  scene(signedIn(ann, work, phone), s =>
    s
      .click(button('Menu'))
      .click(button('Accounts'))
      .click(button('Settings of Work'))
      .click(button('Log out of Work'))
      .expect(HtmlLocator.role('dialog', { name: 'Log out' }))
      .toHaveText(/log out of Work \(Telegram\)\?/)
      .click(button('Log out'))
      .resolve(LogOut, Message.LoggedOut({ accountId: 't2' }))
      .expect(HtmlLocator.role('region', { name: 'Telegram' }))
      .toHaveText(/^(?!.*Work)/)
      .expect(HtmlLocator.role('region', { name: 'WhatsApp' }))
      .toExist(),
  )
})

test('Back closes the dialog over the settings first', () => {
  const open = UiStruct.evolve(signedIn(ann, work), {
    settingsOpen: () => true,
    settingsTab: () => 'Home' as const,
  })
  expect(backMessage(open)).toEqual(Option.some(Message.ClosedSettings()))
  story(open, s => {
    s.send(Message.ClickedLogOut({ accountId: 't2' }))
    expect(backMessage(s.model)).toEqual(
      Option.some(Message.ClosedLogOutDialog()),
    )
  })
})

test('any way a chat opens makes its account the one actions are for', () => {
  // Only what it asks for matters here, not the answers.
  const s = Story.start(App, {})
    .given(signedIn(ann, work))
    .send(Message.ClickedFoundMessage({ chatId: 't2:1', messageId: '1048576' }))
  expect(s.model.selectedAccountId).toBe('t2')
  expect(s.pending.map(item => item.command.args)).toContainEqual(
    expect.objectContaining({ accountId: 't2', chatId: 't2:1' }),
  )
})

test('Saved messages opens the only account’s, or asks whose', () => {
  story(signedIn(insta, work), s => {
    s.send(Message.ClickedSavedMessages()).resolve(
      LoadHistory,
      Message.FailedHistory({ id: 't2:9' }),
    )
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('t2:9')
  })
  scene(signedIn(ann, work, insta), s =>
    s
      .click(button('Menu'))
      .click(button('Saved messages'))
      .expect(HtmlLocator.role('dialog', { name: 'Saved messages of' }))
      // Instagram has none.
      .toHaveText(/^(?!.*ann\.pics)/),
  )
  story(signedIn(ann, work), s => {
    s.send(Message.ClickedSavedMessages())
    expect(s.pending).toEqual([])
    s.send(Message.ChoseAccount({ accountId: 't2' })).resolve(
      LoadHistory,
      Message.FailedHistory({ id: 't2:9' }),
    )
    expect(Option.getOrUndefined(s.model.maybeOpenChatId)).toBe('t2:9')
    expect(Option.isNone(s.model.accountChooser)).toBe(true)
  })
  scene(signedIn(insta), s =>
    s.click(button('Menu')).expect(button('Saved messages')).toBeAbsent(),
  )
})

const url = 'https://t.me/durov'

test('a Telegram link in another network’s chat opens with a Telegram account', () => {
  const asked = (model: Model) =>
    Story.start(App, {})
      .given(model)
      .send(Message.ClickedLink({ url }))
      .pending.map(item => [item.command.name, item.command.args])
  expect(asked(signedIn(work, ann, phone))).toEqual([
    [OpenNetworkLink.name, { accountId: 't2', url }],
  ])
  expect(asked(signedIn(phone, ann))).toEqual([
    [OpenNetworkLink.name, { accountId: 't1', url }],
  ])
  expect(asked(signedIn(phone))).toEqual([[OpenLink.name, { url }]])
  // Two could open it: the person says which.
  story(signedIn(phone, ann, work), s => {
    s.send(Message.ClickedLink({ url }))
    expect(s.pending).toEqual([])
    s.send(Message.ChoseAccount({ accountId: 't2' })).resolve(
      OpenNetworkLink,
      Message.FoundLinkTarget({
        accountId: 't2',
        url,
        target: LinkTarget.Notice({ reason: 'No such chat' }),
      }),
    )
    expect(s.model.notice).toBe('No such chat')
  })
})

const found = (id: string, title: string): StoredFace => ({
  id,
  time: '',
  preview: '',
  unread: 0,
  receipt: 'none',
  lines: [],
  title,
  kind: 'Channel',
})

const lineAt = (date: number, text: string) => ({
  text,
  time: '',
  mine: false,
  date,
  id: '1048576',
})

test('the search looks in every account, and is done once all have answered', () => {
  story(signedIn(ann, work), s => {
    s.send(Message.UpdatedQuery({ value: 'news' })).send(
      Message.SearchPaused({ query: 'news' }),
    )
    expect(s.pending.map(item => item.command.args)).toEqual([
      { accountId: 't1', query: 'news' },
      { accountId: 't2', query: 'news' },
    ])
    s.keepPending(SearchTelegram).send(
      Message.FoundChats({
        accountId: 't1',
        query: 'news',
        chats: [{ face: found('t1:-100', 'News'), global: true }],
        messages: [{ chatId: 't1:1', line: lineAt(1, 'old news') }],
      }),
    )
    expect(s.model.search.status).toBe('Loading')
    s.send(
      Message.FoundChats({
        accountId: 't2',
        query: 'news',
        chats: [
          { face: found('t2:-100', 'News'), global: true },
          { face: found('t2:-7', 'Our news'), global: false },
        ],
        messages: [{ chatId: 't2:1', line: lineAt(2, 'new news') }],
      }),
    )
    const { search } = s.model
    expect(search.status).toBe('Done')
    // The same public chat shows once.
    expect(search.chats.map(item => item.face.id)).toEqual(['t1:-100', 't2:-7'])
    expect(search.messages.map(item => item.chatId)).toEqual(['t2:1', 't1:1'])
    const none = Message.FoundChats({
      accountId: 't1',
      query: '',
      chats: [],
      messages: [],
    })
    s.resolve(SearchTelegram, none).resolve(SearchTelegram, none)
  })
})

test('refreshing asks every account', () => {
  story(signedIn(ann, phone), s => {
    s.send(Message.ClickedRefresh())
    expect(s.pending.map(item => item.command.args)).toEqual([
      { id: 't1' },
      { id: 'wa' },
    ])
    s.resolve(Refresh, Message.FailedRefresh()).resolve(
      Refresh,
      Message.FailedRefresh(),
    )
  })
})

test('every account’s folders have tabs, whichever chat is open', () => {
  const folders = {
    t1: [{ id: 1, title: 'Family', icon: '' }],
    t2: [{ id: 1, title: 'Clients', icon: '' }],
  }
  const titles = (model: Model) => folderTabs(model).map(tab => tab.title)
  const both = UiStruct.evolve(signedIn(ann, work), { folders: () => folders })
  expect(titles(both)).toEqual([
    'All',
    'Personal',
    'Groups',
    'Channels',
    'Family · Ann',
    'Clients · Work',
  ])
  expect(
    titles(UiStruct.evolve(both, { selectedAccountId: () => 't2' })),
  ).toEqual(titles(both))
  // One account's need no name.
  expect(
    titles(
      UiStruct.evolve(both, { folders: () => ({ t2: folders.t2 }) }),
    ).slice(-1),
  ).toEqual(['Clients'])
})

test('a chat of another account opens with the presence of its own', () => {
  story(signedIn(ann, phone), s => {
    s.send(Message.ClickedChat({ id: 'wa:1' }))
    expect(
      s.pending.map(item => [item.command.name, item.command.args]),
    ).toContainEqual([LoadPresence.name, { accountId: 'wa', chatId: 'wa:1' }])
    s.resolve(LoadPresence, quiet).resolve(
      LoadHistory,
      Message.FailedHistory({ id: 'wa:1' }),
    )
  })
})
