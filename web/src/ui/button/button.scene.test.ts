import * as Effect from 'effect/Effect'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { test } from 'vitest'

import { DemoComponent } from './button'

const save = HtmlLocator.role('button', { name: 'Save' })
const status = HtmlLocator.role('status')

test('activates with click, Enter, and Space, and ignores other keys', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(DemoComponent, {})
    s.expect(save)
      .toHaveAttributes({
        class: /\bui-button\b/,
        type: 'button',
        'data-variant': 'default',
        'data-size': 'default',
        'data-loading': 'false',
      })
      .expect(save)
      .toBeDisabled(false)
      .expect(HtmlLocator.role('button', { name: 'Archive' }))
      .toHaveAttribute('data-variant', 'secondary')
      .expect(HtmlLocator.role('button', { name: 'More' }))
      .toHaveAttribute('data-variant', 'ghost')
      .expect(HtmlLocator.role('button', { name: 'Delete' }))
      .toHaveAttribute('data-variant', 'destructive')
      .expect(HtmlLocator.role('button', { name: 'Learn more' }))
      .toHaveAttribute('data-variant', 'link')
      .expect(HtmlLocator.role('link', { name: 'Learn more' }))
      .toBeAbsent()
      .expect(HtmlLocator.role('button', { name: 'Pin' }))
      .toHaveAttribute('data-size', 'sm')
      .expect(HtmlLocator.role('button', { name: 'Send' }))
      .toHaveAttribute('data-size', 'lg')
      .expect(HtmlLocator.role('button', { name: 'Close' }))
      .toHaveAttribute('data-size', 'icon')
      .expect(
        Locator.inside(
          HtmlLocator.role('button', { name: 'Close' }),
          Locator.className('ui-button-graphic'),
        ),
      )
      .toExist()
      .expect(HtmlLocator.role('button', { name: 'Mute' }))
      .toBeDisabled()
      .expect(HtmlLocator.role('button', { name: 'Mute' }))
      .toHaveAttribute('aria-disabled', 'true')
      .expect(HtmlLocator.role('button', { name: 'Publishing' }))
      .toHaveAttributes({
        'aria-busy': 'true',
        'aria-disabled': 'true',
        disabled: false,
      })
      .expect(
        Locator.inside(
          HtmlLocator.role('button', { name: 'Publishing' }),
          Locator.className('ui-spinner'),
        ),
      )
      .toExist()
      .expect(
        Locator.inside(
          HtmlLocator.role('button', { name: 'Publishing' }),
          HtmlLocator.role('status'),
        ),
      )
      .toBeAbsent()
      .expect(HtmlLocator.role('button', { name: 'Publish' }))
      .toHaveAttribute('aria-busy', false)
      .expect(HtmlLocator.role('button', { name: 'Post' }))
      .toHaveAttribute('type', 'submit')
      .expect(status)
      .toHaveText('idle:0')
      .keydown(save, 'Escape')
      .expectIgnored()
      .expect(status)
      .toHaveText('idle:0')
      .keydown(save, 'Enter', { ctrl: true })
      .expectIgnored()
      .expect(status)
      .toHaveText('idle:0')
      .click(save)
      .expect(status)
      .toHaveText('Save:1')
      .keydown(save, 'Enter')
      .expect(status)
      .toHaveText('Save:2')
      .keydown(save, ' ')
      .expect(status)
      .toHaveText('Save:3')
      .click(HtmlLocator.role('button', { name: 'Delete' }))
      .expect(status)
      .toHaveText('Delete:4')
      .click(HtmlLocator.role('button', { name: 'Close' }))
      .expect(status)
      .toHaveText('Close:5')
      .keydown(HtmlLocator.role('button', { name: 'Learn more' }), 'Enter')
      .expect(status)
      .toHaveText('Learn more:6')
      .click(HtmlLocator.role('button', { name: 'Post' }))
      .expect(status)
      .toHaveText('Post:7')
      .click(HtmlLocator.role('button', { name: 'Publish' }))
      .expect(status)
      .toHaveText('Publish:8')
      .expect(HtmlLocator.role('button', { name: 'Publish' }))
      .toHaveAttributes({
        'aria-busy': 'true',
        'aria-disabled': 'true',
        disabled: false,
      })
  }).pipe(Effect.scoped, Effect.runSync)
})
