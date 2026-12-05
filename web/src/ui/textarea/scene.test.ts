import * as Effect from 'effect/Effect'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { test } from 'vitest'

import { demo } from './textarea'

test('typing grows the mirror and keeps the accessible name', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(demo, {})
    s.expect(HtmlLocator.role('textbox', { name: 'Message' }))
      .toHaveValue('')
      .expect(HtmlLocator.role('textbox', { name: 'Message' }))
      .toHaveAttribute('rows', '1')
      .expect(Locator.className('ui-textarea-grow'))
      .toHaveAttribute('data-value', '\n')
      .type(HtmlLocator.role('textbox', { name: 'Message' }), 'Hello\nthere')
      .expect(HtmlLocator.role('textbox', { name: 'Message' }))
      .toHaveValue('Hello\nthere')
      .expect(Locator.className('ui-textarea-grow'))
      .toHaveAttribute('data-value', 'Hello\nthere\n')
      .expect(HtmlLocator.role('textbox', { name: 'Message' }))
      .toHaveAttribute('placeholder', 'Write a message')
  }).pipe(Effect.scoped, Effect.runSync)
})
