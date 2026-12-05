import * as Effect from 'effect/Effect'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { test } from 'vitest'

import { demo } from './formField'

test('error text is described, then clears when the value is present', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(demo, {})
    s.expect(HtmlLocator.role('textbox', { name: 'Display name' }))
      .toHaveAttributes({
        'aria-invalid': 'true',
        'aria-describedby': 'display-name-description display-name-error',
        'aria-errormessage': 'display-name-error',
      })
      .expect(HtmlLocator.role('alert'))
      .toHaveText('Name is required')
      .expect(Locator.attr('id', 'display-name-description'))
      .toHaveText(/Shown on your profile/)
      .type(HtmlLocator.role('textbox', { name: 'Display name' }), 'Ada')
      .expect(HtmlLocator.role('textbox', { name: 'Display name' }))
      .toHaveValue('Ada')
      .expect(HtmlLocator.role('textbox', { name: 'Display name' }))
      .toHaveAttributes({
        'aria-invalid': 'false',
        'aria-describedby': 'display-name-description',
      })
      .expect(HtmlLocator.role('alert'))
      .toBeAbsent()
      .click(HtmlLocator.role('button', { name: 'Clear name' }))
      .expect(HtmlLocator.role('textbox', { name: 'Display name' }))
      .toHaveValue('')
      .expect(HtmlLocator.role('alert'))
      .toHaveText('Name is required')
      .expect(HtmlLocator.role('textbox', { name: 'Display name' }))
      .toHaveAttribute('aria-invalid', 'true')
  }).pipe(Effect.scoped, Effect.runSync)
})
