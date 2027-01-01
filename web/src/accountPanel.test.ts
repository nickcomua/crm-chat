import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { CallAccount } from './accountPanel'
import { EmojiField } from './emojiField'
import { SwipeGestures } from './gestures'
// main.ts first: the page's modules import each other.
import { App, BACK_EVENT, Message, type Model, initialModel } from './main'

const seeded: Model = UiStruct.evolve(initialModel, {
  login: { _tag: 'Closed' },
  accounts: [
    {
      id: 'a',
      title: 'Me',
      network: 'telegram',
      chats: [{ id: 'a:b', title: 'B', kind: 'Dialog' }],
    },
  ],
  reportedFeatures: [
    {
      network: 'telegram',
      features: ['devices', 'ownDetails', 'privacy', 'storage'],
    },
  ],
  selectedAccountId: 'a',
  connection: { a: 'Ready' },
})

const device = (id: string, current: boolean) => ({
  id,
  name: id,
  since: 1,
  active: 2,
  current,
  canEnd: !current,
})

const devices = (...ids: ReadonlyArray<string>) => ({
  devices: [device('here', true), ...ids.map(id => device(id, false))],
  endsOthers: ids.length > 0,
  idleDays: 180,
  idleChoices: [7, 180],
})

const answer = (command: string, value: unknown) =>
  Message.CompletedAccountCall({ accountId: 'a', command, value })

const calls = (s: Story.Steps<typeof App>): ReadonlyArray<unknown> =>
  s.pending
    .filter(({ command }) => command.name === 'CallAccount')
    .map(({ command }) => command.args)

test('a device is logged out only after two questions', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const panel = () => Option.getOrThrow(s.model.accountPanel)
    s.given(seeded)
      .send(Message.ClickedAccountSettings({ accountId: 'a' }))
      .send(Message.OpenedAccountPage({ page: 'Devices' }))
      .resolve(CallAccount, answer('devices', devices('phone')))
    const ask = Message.AskedAccountCall({
      command: 'end_device',
      args: { device: 'phone' },
      questions: ['Log it out?', 'Really?'],
      act: 'Log out',
    })
    s.send(ask)
    expect(calls(s)).toEqual([])
    s.send(Message.AnsweredAccountQuestion({ yes: true }))
    expect(calls(s)).toEqual([])
    // No at the second question is no.
    s.send(Message.AnsweredAccountQuestion({ yes: false }))
    expect(Option.isNone(panel().asking)).toBe(true)
    s.send(ask)
      .send(Message.AnsweredAccountQuestion({ yes: true }))
      .send(Message.AnsweredAccountQuestion({ yes: true }))
    expect(calls(s)).toEqual([
      { accountId: 'a', command: 'end_device', args: { device: 'phone' } },
    ])
    // Then the list is asked for again.
    s.resolve(CallAccount, answer('end_device', null))
    expect(calls(s)).toEqual([{ accountId: 'a', command: 'devices', args: {} }])
    s.resolve(CallAccount, answer('devices', devices()))
    expect(Option.getOrThrow(panel().devices).devices).toHaveLength(1)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a refusal is said and changes nothing; a new name is the account’s', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    const panel = () => Option.getOrThrow(s.model.accountPanel)
    const details = { name: 'Me', can: ['name', 'lastName', 'username'] }
    s.given(seeded)
      .send(Message.ClickedAccountSettings({ accountId: 'a' }))
      .send(Message.OpenedAccountPage({ page: 'Details' }))
      .resolve(CallAccount, answer('own_details', details))
      .send(Message.UpdatedAccountField({ field: 'username', value: 'taken' }))
    const change = Message.AskedAccountCall({
      command: 'change_details',
      args: { change: { _tag: 'Username', username: 'taken' } },
      questions: [],
      act: '',
    })
    s.send(change).resolve(
      CallAccount,
      Message.FailedAccountCall({
        accountId: 'a',
        command: 'change_details',
        error: 'Someone has this username already.',
      }),
    )
    expect(panel()).toMatchObject({
      busy: false,
      note: 'Someone has this username already.',
      fields: { username: 'taken' },
    })
    s.send(change).resolve(
      CallAccount,
      answer('change_details', {
        ...details,
        name: 'Ann',
        lastName: 'Example',
      }),
    )
    expect(s.model.accounts[0]?.title).toBe('Ann Example')
    expect(panel().fields).toEqual({})
    // What is not the shape known is not shown.
    s.send(change).resolve(CallAccount, answer('change_details', { name: 1 }))
    expect(panel().note).toMatch(/unexpected/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('an answer for an account whose panel is closed is dropped', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(seeded)
      .send(Message.ClickedAccountSettings({ accountId: 'a' }))
      .send(Message.OpenedAccountPage({ page: 'Devices' }))
      .keepPending(CallAccount)
      .send(Message.ClosedAccountSettings())
      .resolve(CallAccount, answer('devices', devices()))
    expect(Option.isNone(s.model.accountPanel)).toBe(true)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the menu has the pages of the network, and Back goes out step by step', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const page = (name: string) => HtmlLocator.role('region', { name })
    s.given({ ...seeded, settingsOpen: true, settingsTab: 'Home' })
      .click(HtmlLocator.role('button', { name: 'Settings of Me' }))
      .expect(page('Me'))
      .toHaveText(/Name and username.*Privacy.*Devices.*Storage/s)
      .expect(HtmlLocator.role('button', { name: 'Passkeys' }))
      .toBeAbsent()
      .click(HtmlLocator.role('button', { name: 'Storage' }))
      .resolve(
        CallAccount,
        answer('storage', {
          parts: [{ kind: 'photos', size: 2048, count: 2 }],
          chats: [{ chatId: 'a:b', title: 'B', size: 2048, count: 2 }],
          database: 1024,
          onlyHere: 4096,
        }),
      )
      .expect(page('Storage'))
      // What is nowhere else is never cleared, and the page says so.
      .toHaveText(/never deletes what is only on this device.*4\.0 KB/s)
      .click(HtmlLocator.role('button', { name: 'Clear B' }))
      .expect(HtmlLocator.role('alertdialog', { name: 'Are you sure?' }))
      .toHaveText(/loaded again when you open them/)
      .fireCustomEvent(BACK_EVENT)
      .expect(HtmlLocator.role('alertdialog', { name: 'Are you sure?' }))
      .toBeAbsent()
      .fireCustomEvent(BACK_EVENT)
      .expect(page('Me'))
      .toHaveText(/Devices/)
      .fireCustomEvent(BACK_EVENT)
      .expect(page('Me'))
      .toBeAbsent()
      .expect(HtmlLocator.role('dialog', { name: 'Settings' }))
      .toBeAbsent()
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the header’s words lead to the switch, which a refusal leaves off', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const setting = (audience: string) => ({
      key: 'activityStatus',
      audience,
      choices: ['contacts', 'nobody'],
      namesAlways: false,
      namesNever: false,
      note: 'Turned off, you do not see it of others either.',
    })
    const online = HtmlLocator.role('switch', {
      name: 'Show when you’re online',
    })
    const words = HtmlLocator.role('button', {
      name: 'not shown: your online status is off',
    })
    s.given({
      ...seeded,
      accounts: [
        {
          id: 'a',
          title: 'Me',
          network: 'instagram',
          chats: [{ id: 'a:b', title: 'B', kind: 'Dialog' }],
        },
      ],
      reportedFeatures: [
        { network: 'instagram', features: ['presence', 'privacy'] },
      ],
      maybeOpenChatId: Option.some('a:b'),
      presence: { 'a:b': { _tag: 'Off' } },
      settings: { ...seeded.settings, ghost: true },
    })
      .expectMount(SwipeGestures({ back: true, reply: true }))
      .expectMount(EmojiField({ text: '' }))
      .click(words)
      .resolve(CallAccount, answer('privacy', [setting('nobody')]))
      .expect(HtmlLocator.role('region', { name: 'Privacy' }))
      .toHaveText(/do not see it of others either/)
      .expect(online)
      .toHaveAttribute('aria-checked', 'false')
      .click(online)
    expect(
      s.pending
        .filter(({ command }) => command.name === 'CallAccount')
        .map(({ command }) => command.args),
    ).toEqual([
      {
        accountId: 'a',
        command: 'set_privacy',
        args: {
          key: 'activityStatus',
          rule: { audience: 'contacts', always: [], never: [] },
        },
      },
    ])
    s.resolve(
      CallAccount,
      Message.FailedAccountCall({
        accountId: 'a',
        command: 'set_privacy',
        error: 'Instagram said no.',
      }),
    )
      .expect(online)
      .toHaveAttribute('aria-checked', 'false')
      .expect(HtmlLocator.role('alert'))
      .toHaveText(/said no/)
      .click(online)
      .resolve(CallAccount, answer('set_privacy', setting('contacts')))
      .expect(online)
      .toHaveAttribute('aria-checked', 'true')
      // Ghost mode goes before it.
      .expect(HtmlLocator.role('region', { name: 'Privacy' }))
      .toHaveText(/Ghost mode is on/)
  }).pipe(Effect.scoped, Effect.runSync)
})
