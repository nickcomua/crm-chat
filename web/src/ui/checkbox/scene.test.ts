import * as Effect from 'effect/Effect'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { test } from 'vitest'

import { demo } from './checkbox'

const termsHiddenInput = Locator.and(
  Locator.tag('input'),
  Locator.attr('name', 'terms'),
)

test('click and Space toggle, indeterminate commits checked, read-only ignores keys', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(demo, {})
    s.expect(HtmlLocator.role('checkbox', { name: 'Accept terms' }))
      .toBeChecked(false)
      .click(HtmlLocator.role('checkbox', { name: 'Accept terms' }))
      .expect(HtmlLocator.role('checkbox', { name: 'Accept terms' }))
      .toBeChecked()
      .expect(HtmlLocator.role('checkbox', { name: 'Accept terms' }))
      .toHaveAttribute('data-state', 'checked')
      .expect(termsHiddenInput)
      .toHaveValue('on')
      .keydown(HtmlLocator.role('checkbox', { name: 'Accept terms' }), ' ')
      .expect(HtmlLocator.role('checkbox', { name: 'Accept terms' }))
      .toBeChecked(false)
      .expect(termsHiddenInput)
      .toBeAbsent()
      .keydown(HtmlLocator.role('checkbox', { name: 'Accept terms' }), 'a')
      .expectIgnored()
      .expect(HtmlLocator.role('checkbox', { name: 'Some mail' }))
      .toHaveAttribute('aria-checked', 'mixed')
      .click(HtmlLocator.role('checkbox', { name: 'Some mail' }))
      .expect(HtmlLocator.role('checkbox', { name: 'Some mail' }))
      .toBeChecked()
      .expect(HtmlLocator.role('checkbox', { name: 'Some mail' }))
      .toHaveAttribute('aria-checked', 'true')
      .expect(HtmlLocator.role('checkbox', { name: 'Locked mail' }))
      .toHaveAttribute('aria-readonly', 'true')
      .keydown(HtmlLocator.role('checkbox', { name: 'Locked mail' }), ' ')
      .expectIgnored()
      .expect(HtmlLocator.role('checkbox', { name: 'Locked mail' }))
      .toBeChecked()
      .expect(HtmlLocator.role('checkbox', { name: 'Disabled mail' }))
      .toBeDisabled()
      .expect(Locator.text('Accept terms'))
      .toHaveAttribute('for', 'accept-terms')
  }).pipe(Effect.scoped, Effect.runSync)
})
