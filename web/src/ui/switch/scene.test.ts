import * as Effect from 'effect/Effect'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { test } from 'vitest'

import { demo } from './switch'

const notificationsHiddenInput = Locator.and(
  Locator.tag('input'),
  Locator.attr('name', 'notifications'),
)

test('Space and click toggle the switch; read-only and disabled do not', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(demo, {})
    s.expect(HtmlLocator.role('switch', { name: 'Notifications' }))
      .toBeChecked(false)
      .expect(HtmlLocator.role('switch', { name: 'Notifications' }))
      .toHaveAttribute('data-state', 'unchecked')
      .keydown(HtmlLocator.role('switch', { name: 'Notifications' }), ' ')
      .expect(HtmlLocator.role('switch', { name: 'Notifications' }))
      .toBeChecked()
      .expect(notificationsHiddenInput)
      .toHaveValue('on')
      .click(HtmlLocator.role('switch', { name: 'Notifications' }))
      .expect(HtmlLocator.role('switch', { name: 'Notifications' }))
      .toBeChecked(false)
      .keydown(HtmlLocator.role('switch', { name: 'Notifications' }), 'Enter')
      .expect(HtmlLocator.role('switch', { name: 'Notifications' }))
      .toBeChecked()
      .keydown(HtmlLocator.role('switch', { name: 'Notifications' }), 'a')
      .expectIgnored()
      .expect(HtmlLocator.role('switch', { name: 'Locked notifications' }))
      .toHaveAttribute('aria-readonly', 'true')
      .keydown(
        HtmlLocator.role('switch', { name: 'Locked notifications' }),
        ' ',
      )
      .expectIgnored()
      .expect(HtmlLocator.role('switch', { name: 'Locked notifications' }))
      .toBeChecked()
      .expect(HtmlLocator.role('switch', { name: 'Disabled notifications' }))
      .toBeDisabled()
  }).pipe(Effect.scoped, Effect.runSync)
})
