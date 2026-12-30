// main.ts first: the page's modules import each other.
import './main'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import { Login } from './login'
import {
  App,
  BeginLogin,
  BeginNetworkLogin,
  type Model,
  backMessage,
  initialModel,
} from './main'
import { Message } from './message'
import { FocusNumber, StoreRecentCountries, phoneToSend } from './phoneForm'
import { AuthResult } from './telegram'

const form: Model = {
  ...initialModel,
  inApp: true,
  networks: ['telegram', 'whatsapp'],
  login: Login.Editing(),
  authEntry: 'Phone',
  countryIso: 'NL',
  countryDial: '31',
  guessedCountry: 'NL',
}
const quiet = Message.CompletedQuietly()
const phone = (value: string) =>
  Message.UpdatedPhone({ value: Redacted.make(value) })
const code = (value: string) =>
  Message.UpdatedPhoneCode({ value: Redacted.make(value) })

const number = HtmlLocator.role('textbox', { name: 'Phone number' })
const codeField = HtmlLocator.role('textbox', { name: 'Country code' })
const countryButton = HtmlLocator.role('button', { name: 'Country' })
const list = HtmlLocator.role('dialog', { name: 'Country' })
const card = HtmlLocator.role('region', { name: 'Telegram login' })

test.each([
  ['Telegram', form],
  [
    'WhatsApp',
    { ...form, login: Login.Network({ network: 'whatsapp', method: 'Phone' }) },
  ],
] as const)('%s: a pasted number brings its country', (network, model) => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    s.given(model)
      .expect(codeField)
      .toHaveValue('+31')
      .type(number, '+84 (0)912 345 678')
      .expect(codeField)
      .toHaveValue('+84')
      .expect(number)
      .toHaveValue('(0)912 345 678')
      .expect(countryButton)
      .toHaveText(/Vietnam/)
      .expect(HtmlLocator.role('region', { name: `${network} login` }))
      .toHaveText(/Will be sent as \+84 912 345 678/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('the number is sent whole, and its country is the first next time', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(form)
      .send(phone('0084 912-345-678'))
      .send(Message.ClickedPhoneLogin())
    expect(phoneToSend(s.model)).toBe('+84912345678')
    expect(s.model.recentCountries).toEqual(['VN'])
    expect(s.model.status).toBe('Busy')
    s.resolve(StoreRecentCountries, quiet).resolve(
      BeginLogin,
      Message.SucceededAuthenticate({
        sourceId: '',
        result: AuthResult.Code({ id: 'tg' }),
      }),
    )
    // The number the code went to, to read it over.
    const shown = yield* HtmlScene.make(App, {})
    shown
      .given(s.model)
      .expect(card)
      .toHaveText(/\+84 912 345 678/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a number without a country is asked for one', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given({ ...form, countryIso: '', countryDial: '' }).send(
      Message.ClickedPhoneLogin(),
    )
    expect(s.model.error).toBe('Enter your phone number')
    s.send(phone('912345678')).send(Message.ClickedPhoneLogin())
    expect(s.model.error).toBe('Choose the country of the number')
    // Half a code is no number either.
    s.given(form).send(phone('+8')).send(Message.ClickedPhoneLogin())
    expect(s.model.error).toBe('Enter your phone number')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('an unusual length is a hint, and the login begins', () => {
  Effect.gen(function* () {
    const shown = yield* HtmlScene.make(App, {})
    shown
      .given(form)
      .type(number, '+84 912 345')
      .expect(card)
      .toHaveText(/Digits after the code: 6, usually 9\./)
    const s = yield* Story.make(App, {})
    s.given({
      ...form,
      login: Login.Network({ network: 'whatsapp', method: 'Phone' }),
    })
      .send(phone('+84 912 345'))
      .send(Message.ClickedPhoneLogin())
    expect(s.model.status).toBe('Busy')
    s.resolve(StoreRecentCountries, quiet).resolve(
      BeginNetworkLogin,
      Message.FailedAuthenticate({ sourceId: '', error: 'Not a number' }),
    )
    expect(s.model.error).toBe('Not a number')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('digits typed past the code go on in the number', () => {
  Effect.gen(function* () {
    const s = yield* Story.make(App, {})
    s.given(form).send(code('+8'))
    expect(s.model.countryIso).toBe('')
    s.send(code('+84'))
    expect(s.model.countryIso).toBe('VN')
    s.send(code('+849')).resolve(FocusNumber, quiet)
    expect(s.model.countryDial).toBe('84')
    expect(Redacted.value(s.model.phone)).toBe('9')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a country is found, chosen, and its list closes', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(App, {})
    const search = HtmlLocator.role('searchbox', {
      name: 'Search by name or code',
    })
    s.given({ ...form, recentCountries: ['UA'] })
      .click(countryButton)
      .expect(list)
      .toExist()
      .expect(HtmlLocator.role('list', { name: 'Suggested' }))
      .toHaveText('Ukraine+380Netherlands+31')
      .type(search, 'zzz')
      .expect(list)
      .toHaveText(/No country by that name or code/)
      .type(search, '+84')
      .click(HtmlLocator.role('button', { name: 'Vietnam, +84' }))
      .resolve(FocusNumber, quiet)
      .expect(list)
      .toBeAbsent()
      .expect(codeField)
      .toHaveValue('+84')
    expect(backMessage({ ...form, countryOpen: true })).toEqual(
      Option.some(Message.ClickedCountry()),
    )
  }).pipe(Effect.scoped, Effect.runSync)
})
