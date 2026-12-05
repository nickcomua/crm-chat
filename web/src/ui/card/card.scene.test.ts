import * as Effect from 'effect/Effect'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { test } from 'vitest'

import { DemoComponent } from './card'

test('card exposes title, description, and content', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(DemoComponent, {})
    s.expect(HtmlLocator.role('article', { name: 'Billing question' }))
      .toExist()
      .expect(HtmlLocator.role('heading', { name: 'Billing question' }))
      .toExist()
      .expect(HtmlLocator.role('article', { name: 'Billing question' }))
      .toHaveText(/Ada asked about invoice 1042\./)
      .expect(HtmlLocator.role('article', { name: 'Billing question' }))
      .toHaveText(/Opened from the saved chat\./)
      .expect(HtmlLocator.role('article', { name: 'Billing question' }))
      .toHaveText(/New/)
      .expect(HtmlLocator.role('button', { name: 'Note' }))
      .toHaveAttribute('class', /\bui-card-button\b/)
  }).pipe(Effect.scoped, Effect.runSync)
})

test('noting a card announces the noted state and disables the action', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(DemoComponent, {})
    s.click(HtmlLocator.role('button', { name: 'Note' }))
      .expect(HtmlLocator.role('button', { name: 'Noted' }))
      .toBeDisabled()
      .expect(HtmlLocator.role('article', { name: 'Billing question' }))
      .toHaveText(/Noted/)
  }).pipe(Effect.scoped, Effect.runSync)
})
