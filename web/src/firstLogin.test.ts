// The first login: with no account, a shell that logs in to more than
// Telegram opens on the networks' list, and every login leads back to it.
// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { describe, expect, test } from 'vitest'

import { LogOut } from './commands'
import { Login } from './login'
import {
  App,
  BeginLogin,
  BeginNetworkLogin,
  Disconnect,
  Message,
  type Model,
  Restore,
  SubmitAnswer,
  backMessage,
  initialModel,
} from './main'

const networks = ['telegram', 'whatsapp', 'messenger'] as const

/** No account, in an app with other networks' clients. */
const inTheApp: Model = UiStruct.evolve(initialModel, {
  inApp: true,
  networks: [...networks],
  login: Login.Choosing(),
})

const account = {
  id: 'a',
  title: 'Me',
  network: 'whatsapp',
  chats: [],
} satisfies typeof import('./telegram').Account.Type

const gone = Message.CompletedDisconnect()
const failed = Message.FailedAuthenticate({ error: 'offline', sourceId: '' })
const other = HtmlLocator.role('button', { name: 'Other networks' })
const cancel = HtmlLocator.role('button', { name: 'Cancel' })
const list = HtmlLocator.role('region', { name: 'Add account' })

type AppStory = Effect.Success<ReturnType<typeof makeStory>>
const makeStory = () => Story.make(App, {})
const story = (given: Model, run: (s: AppStory) => void) =>
  Effect.gen(function* () {
    const s = yield* makeStory()
    s.given(given)
    run(s)
  }).pipe(Effect.scoped, Effect.runSync)

/** Every screen of Telegram's login. */
const telegramScreens: ReadonlyArray<readonly [string, Partial<Model>]> = [
  ['the QR code to begin', { login: Login.Editing(), authEntry: 'Qr' }],
  ['the phone number', { login: Login.Editing(), authEntry: 'Phone' }],
  ['the QR code', { login: Login.Qr({ id: 'tg', image: 'data:,' }) }],
  ['the code', { login: Login.Code({ id: 'tg' }) }],
  ['the e-mail address', { login: Login.Email({ id: 'tg' }) }],
  [
    'the code from an e-mail',
    { login: Login.EmailCode({ id: 'tg', address: 'a***@b.c' }) },
  ],
  ['the password', { login: Login.Password({ id: 'tg' }) }],
]

describe('the first login in an app with other networks', () => {
  test('a start with no account opens the networks, and begins no login', () => {
    story({ ...inTheApp, login: Login.Editing(), starting: true }, s => {
      s.send(
        Message.CompletedRestore({ accounts: [], networks: [...networks] }),
      )
      expect(s.model.login).toEqual(Login.Choosing())
      expect(s.model.status).toBe('Ready')
      expect(s.pending.map(({ command }) => command.name)).not.toContain(
        'BeginLogin',
      )
      // Nothing to go back to: the shell does its own Back.
      expect(backMessage(s.model)).toEqual(Option.none())
    })
  })

  test('the list has Telegram beside the others, and no Cancel', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(inTheApp)
        .expect(list)
        .toExist()
        .expect(HtmlLocator.role('button', { name: 'Telegram' }))
        .toExist()
        .expect(HtmlLocator.role('button', { name: 'WhatsApp' }))
        .toExist()
        .expect(cancel)
        .toBeAbsent()
        .click(HtmlLocator.role('button', { name: 'WhatsApp' }))
        .resolve(BeginNetworkLogin, failed)
        // A login that failed leads back too.
        .expect(HtmlLocator.role('region', { name: 'WhatsApp login' }))
        .toExist()
        .expect(cancel)
        .toBeAbsent()
        .click(other)
        .expect(list)
        .toExist()
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test.each(telegramScreens)('from %s, back to the networks', (_, screen) => {
    const given: Model = { ...inTheApp, ...screen }
    const begun = 'id' in given.login
    expect(backMessage(given)).toEqual(Option.some(Message.ClickedAddAccount()))
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(given).expect(cancel).toBeAbsent().click(other)
      // The account the login began goes.
      if (begun) {
        s.resolve(Disconnect, gone)
      }
      s.expect(list).toExist()
    }).pipe(Effect.scoped, Effect.runSync)
    story(given, s => {
      s.send(Message.ClickedCancel())
      if (begun) {
        s.resolve(Disconnect, gone)
      }
      expect(s.model.login).toEqual(Login.Choosing())
    })
  })

  test('Telegram is chosen from the list, and its failed login leads back', () => {
    story(inTheApp, s => {
      s.send(Message.ClickedNetwork({ network: 'telegram' })).resolve(
        BeginLogin,
        failed,
      )
      expect(s.model.error).toBe('offline')
      s.send(Message.ClickedAddAccount())
      expect(s.model.login).toEqual(Login.Choosing())
      expect(s.model.error).toBe('')
    })
  })

  test('a wrong code leads back as well', () => {
    story({ ...inTheApp, login: Login.Code({ id: 'tg' }) }, s => {
      // Nothing written yet: nothing is sent.
      s.send(Message.SubmittedAnswer())
      expect(s.model.error).toBe('Enter the code')
      expect(s.model.status).toBe('Ready')
      s.send(Message.UpdatedAnswer({ value: Redacted.make('12345') })).send(
        Message.SubmittedAnswer(),
      )
      s.resolve(
        SubmitAnswer,
        Message.FailedAuthenticate({ error: 'wrong', sourceId: 'tg' }),
      )
      s.send(Message.ClickedAddAccount()).resolve(Disconnect, gone)
      expect(s.model.login).toEqual(Login.Choosing())
    })
  })

  test('another network’s login cancelled goes back to the list', () => {
    const login = Login.Network({ network: 'messenger', id: 'fb' })
    story({ ...inTheApp, login }, s => {
      expect(backMessage(s.model)).toEqual(
        Option.some(Message.ClickedAddAccount()),
      )
      s.send(Message.ClickedCancel()).resolve(Disconnect, gone)
      expect(s.model.login).toEqual(Login.Choosing())
    })
  })

  test('logging out the last account shows the networks', () => {
    const last: Model = {
      ...inTheApp,
      login: Login.Closed(),
      accounts: [account],
      selectedAccountId: 'a',
    }
    story(last, s => {
      s.send(Message.ClickedLogOut({ accountId: 'a' }))
        .send(Message.ConfirmedLogOut())
        .resolve(LogOut, Message.LoggedOut({ accountId: 'a' }))
      expect(s.model.login).toEqual(Login.Choosing())
      expect(s.model.status).toBe('Ready')
      expect(s.pending).toEqual([])
    })
  })

  test('with an account, Telegram’s login has both the list and Cancel', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given({
        ...inTheApp,
        login: Login.Editing(),
        accounts: [account],
        selectedAccountId: 'a',
      })
        .expect(cancel)
        .toExist()
        .click(other)
        .expect(list)
        .toExist()
        .click(cancel)
        .expect(list)
        .toBeAbsent()
    }).pipe(Effect.scoped, Effect.runSync)
  })
})

describe('the first login in the browser', () => {
  test('starts Telegram’s QR login, with no list to go to', () => {
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.resolve(
        Restore,
        Message.CompletedRestore({ accounts: [], networks: ['telegram'] }),
      )
        .resolve(BeginLogin, failed)
        .expect(HtmlLocator.role('region', { name: 'Telegram login' }))
        .toExist()
        .expect(other)
        .toBeAbsent()
        .expect(cancel)
        .toBeAbsent()
    }).pipe(Effect.scoped, Effect.runSync)
  })

  test.each([
    ['code', Login.Code({ id: 'tg' })],
    ['password', Login.Password({ id: 'tg' })],
  ])('a wrong number is put right from the %s', (_, login) => {
    const typed: Model = {
      ...initialModel,
      login,
      authEntry: 'Phone',
      countryIso: 'US',
      countryDial: '1',
      recentCountries: ['US'],
      phone: Redacted.make('5550100'),
      answer: Redacted.make('123'),
    }
    Effect.gen(function* () {
      const s = yield* HtmlScene.make(App, {})
      s.given(typed)
        .expect(HtmlLocator.role('region', { name: 'Telegram login' }))
        .toHaveText(/\+1 555 010 0/)
        .click(HtmlLocator.role('button', { name: 'Change number' }))
        .resolve(Disconnect, gone)
        .expect(HtmlLocator.label('Phone number'))
        .toHaveValue('5550100')
    }).pipe(Effect.scoped, Effect.runSync)
    story(typed, s => {
      s.send(Message.ClickedPhoneForm())
      expect(s.pending.map(({ command }) => command.name)).toEqual([
        'Disconnect',
      ])
      s.resolve(Disconnect, gone)
      expect(s.model.login).toEqual(Login.Editing())
      expect(Redacted.value(s.model.answer)).toBe('')
      // The put-right number begins a login of its own.
      s.send(Message.ClickedPhoneLogin())
      expect(s.pending.map(({ command }) => command.name)).toEqual([
        'BeginLogin',
      ])
      s.resolve(BeginLogin, failed)
    })
  })

  test('Cancel with no account goes back to Telegram’s first screen', () => {
    story({ ...initialModel, login: Login.Code({ id: 'tg' }) }, s => {
      expect(backMessage(s.model)).toEqual(Option.some(Message.ClickedCancel()))
      s.send(Message.ClickedCancel()).resolve(Disconnect, gone)
      expect(s.model.login).toEqual(Login.Editing())
    })
  })
})
