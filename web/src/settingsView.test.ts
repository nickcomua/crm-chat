import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'

import { CallAccount } from './accountPanel'
import { App, Message, type Model, backMessage, initialModel } from './main'
import type { SettingsTab } from './settingsSchema'
import { foundSettings } from './settingsView'

let wide = true
beforeEach(() => {
  wide = true
  vi.spyOn(window, 'matchMedia').mockImplementation(query =>
    Object.assign(new EventTarget(), {
      matches: wide,
      media: query,
      onchange: null,
      addListener: () => undefined,
      removeListener: () => undefined,
    }),
  )
})
afterEach(() => {
  vi.restoreAllMocks()
})

const base: Model = UiStruct.evolve(initialModel, {
  login: () => ({ _tag: 'Closed' as const }),
  accounts: () => [
    { id: 'a', title: 'Me', network: 'telegram' as const, chats: [] },
    { id: 'w', title: 'Work', network: 'whatsapp' as const, chats: [] },
  ],
  reportedFeatures: () => [
    {
      network: 'telegram' as const,
      features: ['privacy', 'devices', 'storage'] as const,
    },
  ],
  selectedAccountId: () => 'a',
  connection: () => ({ a: 'Ready' as const, w: 'Ready' as const }),
  settingsOpen: () => true,
  settingsTab: () => 'Home' as const,
})

const android: Model = { ...base, inApp: true, androidApp: true }
const desktop: Model = {
  ...base,
  inApp: true,
  later: {
    ...base.later,
    desktop: Option.some({ closeToTray: true, openAtLogin: false, tray: true }),
  },
}

const stories: Model = {
  ...base,
  reportedFeatures: [{ network: 'telegram', features: ['stories'] }],
}

const scene = (
  model: Model,
  run: (s: Effect.Success<ReturnType<typeof make>>) => void,
) =>
  Effect.gen(function* () {
    const s = yield* make()
    run(s.given(model))
  }).pipe(Effect.scoped, Effect.runSync)
const make = () => HtmlScene.make(App, {})

const button = (name: string | RegExp) => HtmlLocator.role('button', { name })
const region = (name: string) => HtmlLocator.role('region', { name })

type Role = 'button' | 'combobox' | 'radiogroup' | 'region' | 'switch'

/** Every setting of the app, on its page. */
const places: ReadonlyArray<
  readonly [model: Model, tab: SettingsTab, role: Role, name: string | RegExp]
> = [
  [base, 'Privacy', 'switch', 'Ghost mode'],
  [base, 'Privacy', 'switch', 'Streamer mode'],
  [base, 'Privacy', 'region', 'App lock'],
  [base, 'Notifications', 'switch', 'Notifications'],
  [android, 'Notifications', 'switch', 'Native notifications'],
  [android, 'Notifications', 'switch', 'Stay connected to WhatsApp'],
  [android, 'Notifications', 'switch', 'Stay connected to Messenger'],
  [desktop, 'Notifications', 'switch', 'Keep running when closed'],
  [desktop, 'Notifications', 'switch', 'Open at login'],
  [base, 'Appearance', 'combobox', 'Night mode'],
  [base, 'Appearance', 'radiogroup', 'Style'],
  [base, 'Appearance', 'radiogroup', 'Text size'],
  [base, 'Appearance', 'radiogroup', 'Colours'],
  [base, 'Appearance', 'radiogroup', 'Background'],
  [base, 'Chats', 'switch', 'One row per person'],
  [stories, 'Chats', 'switch', 'Stories above the chat list'],
  [android, 'Chats', 'combobox', 'Chats in the share menu'],
  [base, 'Data', 'combobox', 'Photos'],
  [base, 'Data', 'combobox', 'GIFs'],
  [base, 'Data', 'switch', 'Download all chats in the background'],
  [base, 'Data', 'button', 'Storage of Me, Telegram'],
  [{ ...base, crashReport: 'signal 6' }, 'Data', 'button', 'Copy the report'],
  [
    { ...base, pictureReport: { count: 2, text: 'two lines' } },
    'Data',
    'button',
    'Copy the report about pictures',
  ],
  [base, 'Language', 'radiogroup', 'Language'],
]

test('every setting is on its page', () => {
  for (const [model, settingsTab, role, name] of places) {
    scene({ ...model, settingsTab }, s =>
      s.expect(HtmlLocator.role(role, { name })).toExist(),
    )
  }
})

test('a row of the list opens its page and is marked as the open one', () => {
  scene(base, s =>
    s
      .expect(button(/^Privacy and lock/))
      .toHaveAttribute('aria-current', 'page')
      .click(button(/^Language/))
      .expect(region('Language'))
      .toExist()
      .expect(button(/^Language/))
      .toHaveAttribute('aria-current', 'page')
      .expect(region('Privacy and lock'))
      .toBeAbsent(),
  )
})

test('the search finds settings of the app and of each account, and opens them', () => {
  scene(base, s =>
    s
      .type(HtmlLocator.label('Search settings'), 'dev')
      .click(button(/^Devices/))
      .resolve(
        CallAccount,
        Message.FailedAccountCall({
          accountId: 'a',
          command: 'devices',
          error: 'No answer.',
        }),
      )
      .expect(region('Devices'))
      .toExist(),
  )
  scene(base, s =>
    s
      .type(HtmlLocator.label('Search settings'), 'no such thing')
      .expect(HtmlLocator.role('navigation', { name: 'Settings' }))
      .toHaveText(/No setting has this name\./),
  )
  const found = (settingsQuery: string, model = base) =>
    foundSettings({ ...model, settingsQuery }).map(({ title }) => title)
  expect(found('night')).toEqual(['Night mode'])
  // Every word, in any order; also by the account it is of.
  expect(found('telegram privacy')).toEqual(['Privacy'])
  // Only what this app has.
  expect(found('native')).toEqual([])
  expect(found('native', android)).toEqual(['Native notifications'])
})

test('Back leaves the page for the list on a phone, and the settings beside it', () => {
  const at = (model: Partial<Model>) =>
    Option.getOrUndefined(backMessage({ ...base, ...model }))
  expect(at({ settingsTab: 'Data' })).toEqual(Message.ClosedSettings())
  // What was searched for goes first.
  expect(at({ settingsQuery: 'x' })).toEqual(
    Message.UpdatedSettingsQuery({ value: '' }),
  )
  wide = false
  expect(at({ settingsTab: 'Data' })).toEqual(
    Message.ClickedSettingsTab({ tab: 'Home' }),
  )
  expect(at({})).toEqual(Message.ClosedSettings())
})
