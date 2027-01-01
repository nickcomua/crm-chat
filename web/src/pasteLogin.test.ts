import * as Effect from 'effect/Effect'
import * as Redacted from 'effect/Redacted'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import {
  App,
  BeginNetworkLogin,
  Disconnect,
  Message,
  type Model,
  initialModel,
} from './main'

const networks = ['telegram', 'whatsapp', 'instagram', 'discord'] as const

const signedIn: Model = UiStruct.evolve(initialModel, {
  login: () => ({ _tag: 'Closed' as const }),
  accounts: () => [
    { id: 'ig', title: 'ann.pics', network: 'instagram' as const, chats: [] },
  ],
  selectedAccountId: () => 'ig',
  inApp: () => true,
  networks: () => networks,
  connection: () => ({ ig: 'LoggedOut' as const }),
})

const makeScene = () => HtmlScene.make(App, {})
const scene = (
  run: (s: Effect.Success<ReturnType<typeof makeScene>>) => void,
) =>
  Effect.gen(function* () {
    const s = yield* makeScene()
    run(s.given(signedIn))
  }).pipe(Effect.scoped, Effect.runSync)

const makeStory = () => Story.make(App, {})
const story = (
  run: (s: Effect.Success<ReturnType<typeof makeStory>>) => void,
) =>
  Effect.gen(function* () {
    const s = yield* makeStory()
    run(s.given(signedIn))
  }).pipe(Effect.scoped, Effect.runSync)

const button = (name: string) => HtmlLocator.role('button', { name })
const refused = (error: string) =>
  Message.FailedAuthenticate({ error, sourceId: '' })
const paste = (value: string) =>
  Message.UpdatedLoginKey({ place: 0, value: Redacted.make(value) })

test('a pasted session leaves the Model as it is sent, and stays out of view', () => {
  story(s => {
    s.send(Message.ClickedAddAccount())
    s.send(Message.ClickedNetwork({ network: 'instagram', method: 'Keys' }))
    // Nothing to begin before there is a paste.
    s.send(Message.SubmittedLoginKeys())
    s.send(paste('  '))
    s.send(Message.SubmittedLoginKeys())
    expect(s.pending).toEqual([])
    s.send(paste('sessionid=secret'))
    expect(JSON.stringify(s.model)).not.toContain('secret')
    s.send(Message.SubmittedLoginKeys())
    expect(s.pending.map(({ command }) => command.args)).toEqual([
      {
        network: 'instagram',
        method: 'Keys',
        keys: [Redacted.make('sessionid=secret')],
      },
    ])
    expect(JSON.stringify(s.pending)).not.toContain('secret')
    expect(s.model.login).toEqual({
      _tag: 'Network',
      network: 'instagram',
      method: 'Keys',
    })
    s.resolve(BeginNetworkLogin, refused('Missing or expired: ds_user_id.'))
    expect(s.model.login).toEqual({
      _tag: 'Network',
      network: 'instagram',
      method: 'Keys',
    })
    expect(s.model.error).toContain('ds_user_id')
  })
})

test('logging in again by paste is for the same account', () => {
  story(s => {
    s.send(Message.ClickedAccountLogin({ accountId: 'ig' }))
    s.resolve(
      BeginNetworkLogin,
      Message.SucceededAuthenticate({
        result: { _tag: 'Window', id: 'ig-window' },
        sourceId: '',
      }),
    )
    // The window it had opened goes.
    s.send(Message.ClickedNetwork({ network: 'instagram', method: 'Keys' }))
    s.resolve(Disconnect, Message.CompletedDisconnect())
    s.send(paste('sessionid=1; ds_user_id=2'))
    s.send(Message.SubmittedLoginKeys())
    expect(s.pending.map(({ command }) => command.args)).toMatchObject([
      { network: 'instagram', method: 'Keys', again: 'ig' },
    ])
    s.resolve(BeginNetworkLogin, refused('no'))
  })
})

test('the paste is a second choice, with a masked field and its warning', () => {
  scene(s => {
    s.click(button('Menu'))
      .click(button('Accounts'))
      .click(button('Add account'))
      .click(button('Discord'))
      .resolve(BeginNetworkLogin, refused('offline'))
      .click(button('Paste a session'))
      .expect(HtmlLocator.role('note'))
      .toHaveText(
        'This gives full access to your account. Paste only your own.',
      )
      .expect(HtmlLocator.label('Discord token'))
      .toHaveAttribute('type', 'password')
      .expect(button('Log in'))
      .toBeDisabled()
      .expect(button('Paste a session'))
      .toBeAbsent()
      .click(button('Use a QR code instead'))
      .resolve(BeginNetworkLogin, refused('offline'))
      .expect(button('Paste a session'))
      .toExist()
  })
})

test('a network without a pasted login does not offer one', () => {
  scene(s => {
    s.click(button('Menu'))
      .click(button('Accounts'))
      .click(button('Add account'))
      .click(button('WhatsApp'))
      .resolve(BeginNetworkLogin, refused('offline'))
      .expect(button('Paste a session'))
      .toBeAbsent()
  })
})
