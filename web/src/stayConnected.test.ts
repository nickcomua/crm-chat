import * as Effect from 'effect/Effect'
import { UiStruct } from 'effect/ui'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { test } from 'vitest'

import { SetStayConnected, StoreSettings } from './commands'
import { App, Message, type Model, initialModel } from './main'

const settings = (androidApp: boolean): Model =>
  UiStruct.evolve(initialModel, {
    login: () => ({ _tag: 'Closed' as const }),
    accounts: () => [
      { id: 'w', title: 'Work', network: 'whatsapp' as const, chats: [] },
    ],
    selectedAccountId: () => 'w',
    connection: () => ({ w: 'Ready' as const }),
    androidApp: () => androidApp,
    inApp: () => true,
    settingsOpen: () => true,
    settingsTab: () => 'Notifications' as const,
  })

const stay = HtmlLocator.role('switch', { name: 'Stay connected to WhatsApp' })

const makeScene = () => HtmlScene.make(App, {})
const scene = (
  model: Model,
  run: (s: Effect.Success<ReturnType<typeof makeScene>>) => void,
) =>
  Effect.gen(function* () {
    const s = yield* makeScene()
    run(s.given(model))
  }).pipe(Effect.scoped, Effect.runSync)

test('the Android app stays connected to WhatsApp unless turned off', () => {
  scene(settings(true), s => {
    s.expect(stay)
      .toBeChecked()
      .click(stay)
      .expectExact(StoreSettings, SetStayConnected.make({ on: false }))
      .resolve(SetStayConnected, Message.CompletedQuietly())
      .resolve(StoreSettings, Message.CompletedQuietly())
      .expect(stay)
      .toHaveAttribute('aria-checked', 'false')
      .click(stay)
      .expectExact(StoreSettings, SetStayConnected.make({ on: true }))
      .resolve(SetStayConnected, Message.CompletedQuietly())
      .resolve(StoreSettings, Message.CompletedQuietly())
      .expect(stay)
      .toBeChecked()
  })
})

test('elsewhere there is no such switch', () => {
  scene(settings(false), s => s.expect(stay).toBeAbsent())
})
