import * as Effect from 'effect/Effect'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { test } from 'vitest'

import { demo } from './input'

test('typing, disabled, and invalid state', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(demo, {})
    s.expect(HtmlLocator.role('textbox', { name: 'Display name' }))
      .toHaveValue('')
      .expect(HtmlLocator.role('textbox', { name: 'Display name' }))
      .toHaveAttributes({
        placeholder: 'Your name',
        autocomplete: 'name',
      })
      .type(HtmlLocator.role('textbox', { name: 'Display name' }), 'Ada')
      .expect(HtmlLocator.role('textbox', { name: 'Display name' }))
      .toHaveValue('Ada')
      .expect(HtmlLocator.role('textbox', { name: 'User id' }))
      .toBeDisabled()
      .expect(HtmlLocator.role('textbox', { name: 'User id' }))
      .toHaveValue('42')
      .expect(HtmlLocator.role('textbox', { name: 'Email' }))
      .toHaveAttributes({
        'aria-invalid': 'true',
        'aria-errormessage': 'ui-input-email-error',
        'aria-describedby': 'ui-input-email-error',
      })
      .expect(Locator.attr('id', 'ui-input-email-error'))
      .toHaveText('Enter a valid email')
  }).pipe(Effect.scoped, Effect.runSync)
})
