import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Story } from 'effect/ui/testing'
import { expect, test } from 'vitest'

import {
  CancelClone,
  LoadCloneWanted,
  LogInAgain,
  SendClonePassword,
  StartAnew,
} from './cloneLogin'
import { SetPushMode, StoreSettings } from './commands'
import { App, Message, type Model, backMessage, initialModel } from './main'

const account = (id: string, network: 'telegram' | 'whatsapp') => ({
  id,
  title: id === 'a' ? 'Work' : 'Other',
  network,
  chats: [],
})

const settings = (extra: Partial<Model> = {}): Model => ({
  ...UiStruct.evolve(initialModel, {
    login: () => ({ _tag: 'Closed' as const }),
    accounts: () => [account('a', 'telegram'), account('w', 'whatsapp')],
    selectedAccountId: () => 'a',
    connection: () => ({ a: 'Ready' as const, w: 'Ready' as const }),
    androidApp: () => true,
    inApp: () => true,
    settingsOpen: () => true,
    settingsTab: () => 'Accounts' as const,
    settings: current => ({ ...current, nativePush: true }),
  }),
  ...extra,
})

const offer = HtmlLocator.role('button', {
  name: 'Log in again for native notifications',
})
const dialog = HtmlLocator.role('dialog', { name: 'Log in again' })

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

const dialogOf = (model: Model) => {
  const open = Option.getOrUndefined(model.cloneDialog)
  if (open === undefined) {
    throw new Error('no dialog')
  }
  return open
}

test('turning native notifications on asks about Telegram’s accounts', () => {
  const off = settings()
  story({ ...off, settings: { ...off.settings, nativePush: false } }, s => {
    s.send(Message.ToggledNativePush())
    expect(s.pending.map(item => item.command.name).sort()).toEqual([
      'LoadCloneWanted',
      'SetPushMode',
      'StoreSettings',
    ])
    s.resolve(StoreSettings, Message.CompletedQuietly())
      .resolve(SetPushMode, Message.CompletedQuietly())
      .resolve(
        LoadCloneWanted,
        Message.GotCloneWanted({ accountId: 'a', wanted: true }),
      )
    expect(s.model.cloneWanted).toEqual(['a'])
    // It asks, and does nothing else by itself.
    expect(Option.isNone(s.model.cloneDialog)).toBe(true)
  })
})

test('only an account that needs a new session is offered one', () => {
  scene(settings(), s => s.expect(offer).toBeAbsent())
  scene(settings({ cloneWanted: ['a'] }), s => s.expect(offer).toExist())
  scene(settings({ cloneWanted: ['a'], androidApp: false }), s =>
    s.expect(offer).toBeAbsent(),
  )
})

test('the dialog says a new device appears before anything is done', () => {
  scene(settings({ cloneWanted: ['a'] }), s => {
    s.click(offer)
      .expect(dialog)
      .toHaveText(/A new device will appear in Telegram’s list of devices/)
      .expect(dialog)
      .toHaveText(/The old one stays there until you end it/)
      .click(HtmlLocator.role('button', { name: 'Log in' }))
      .expectExact(LogInAgain)
      .expect(HtmlLocator.role('button', { name: 'Logging in…' }))
      .toBeDisabled()
      .resolve(LogInAgain, Message.LoggedInAgain({ accountId: 'a' }))
      .expectExact(StartAnew)
      .resolve(StartAnew, Message.CompletedQuietly())
      .expect(dialog)
      .toBeAbsent()
  })
})

test('an account with a password is asked for it, and it is not kept', () => {
  story(settings({ cloneWanted: ['a'] }), s => {
    s.send(Message.ClickedLogInAgain({ accountId: 'a' }))
      .send(Message.ConfirmedLogInAgain())
      .resolve(
        LogInAgain,
        Message.AskedClonePassword({ accountId: 'a', hint: 'first pet' }),
      )
      .send(Message.UpdatedClonePassword({ value: Redacted.make('made up') }))
      .send(Message.SubmittedClonePassword())
      .expectExact(SendClonePassword)
    expect(JSON.stringify(s.pending)).not.toContain('made up')
    expect(Redacted.value(dialogOf(s.model).secret)).toBe('')
    // A wrong one may be tried again.
    s.resolve(
      SendClonePassword,
      Message.FailedLogInAgain({ accountId: 'a', error: 'Wrong password' }),
    )
    expect(dialogOf(s.model)).toMatchObject({
      step: 'Password',
      busy: false,
      error: 'Wrong password',
    })
    // Leaving gives the new session up.
    s.send(Message.ClosedCloneDialog())
      .expectExact(CancelClone)
      .resolve(CancelClone, Message.CompletedQuietly())
    expect(Option.isNone(s.model.cloneDialog)).toBe(true)
  })
})

test('a failure keeps the account and says why; back closes the dialog', () => {
  story(settings({ cloneWanted: ['a'] }), s => {
    s.send(Message.ClickedLogInAgain({ accountId: 'a' }))
      .send(Message.ConfirmedLogInAgain())
      .keepPending(LogInAgain)
      // Not while Telegram is asked.
      .send(Message.ClosedCloneDialog())
      .resolve(
        LogInAgain,
        Message.FailedLogInAgain({ accountId: 'a', error: 'No answer' }),
      )
    expect(dialogOf(s.model)).toMatchObject({ step: 'Ask', error: 'No answer' })
    expect(s.model.accounts.map(({ id }) => id)).toEqual(['a', 'w'])
    expect(s.model.cloneWanted).toEqual(['a'])
    expect(Option.getOrUndefined(backMessage(s.model))?._tag).toBe(
      'ClosedCloneDialog',
    )
  })
})

test('the password step shows the hint, and a wrong password’s error', () => {
  scene(settings({ cloneWanted: ['a'] }), s => {
    s.click(offer)
      .click(HtmlLocator.role('button', { name: 'Log in' }))
      .resolve(
        LogInAgain,
        Message.AskedClonePassword({ accountId: 'a', hint: 'first pet' }),
      )
      .expect(dialog)
      .toHaveText(/Hint: first pet/)
      .type(HtmlLocator.label('Password'), 'made up')
      .click(HtmlLocator.role('button', { name: 'Log in' }))
      .resolve(
        SendClonePassword,
        Message.FailedLogInAgain({
          accountId: 'a',
          error: 'The password is incorrect. Try again.',
        }),
      )
      .expect(HtmlLocator.role('alert'))
      .toHaveText('The password is incorrect. Try again.')
      .expect(HtmlLocator.label('Password'))
      .toHaveValue('')
  })
})
