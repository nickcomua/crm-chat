import * as Effect from 'effect/Effect'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { test } from 'vitest'

import { DemoComponent } from './label'

test('label names its control and typing updates the value', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(DemoComponent, {})
    s.expect(HtmlLocator.role('textbox', { name: 'Display name' }))
      .toHaveValue('')
      .type(HtmlLocator.role('textbox', { name: 'Display name' }), 'Ada')
      .expect(HtmlLocator.role('textbox', { name: 'Display name' }))
      .toHaveValue('Ada')
      .expect(HtmlLocator.role('textbox', { name: 'Display name' }))
      .toHaveAttribute('placeholder', 'Your name')
  }).pipe(Effect.scoped, Effect.runSync)
})
