import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'
import { Html } from 'effect/ui/html'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { test } from 'vitest'

import { demo } from './badge'

const Model = Schema.Struct({
  last: Schema.String,
})

const Message = UiSchema.TaggedEnum({
  PressedAfter: {},
})

const Harness = Html.component({
  name: 'BadgeHarness',
  model: Model,
  message: Message,
}).make({
  init: () => ({ last: 'idle' }),
  update: {
    PressedAfter: $ => $.evolve({ last: 'after' }),
  },
  view: (h, model) =>
    h.div.children(
      demo(h),
      h.button
        .attr('type', 'button')
        .on('click', Message.PressedAfter())
        .on(
          'keydown',
          ({ key, ctrl, alt, meta }) => {
            if (ctrl || alt || meta) {
              return undefined
            }
            if (key === 'Enter' || key === ' ') {
              return Message.PressedAfter()
            }
            return undefined
          },
          { preventDefault: true },
        )
        .children('After'),
      h.span.attr('data-testid', 'last').children(model.last),
    ),
})

const badgeWithVariant = (variant: string) =>
  Locator.and(
    Locator.className('ui-badge'),
    Locator.attr('data-variant', variant),
  )

test('badges expose variant and live name without taking a tab stop', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(Harness, {})
    s.expect(
      Locator.and(
        badgeWithVariant('default'),
        Locator.not(Locator.attr('role')),
      ),
    )
      .toHaveText('Online')
      .expect(badgeWithVariant('secondary'))
      .toHaveText('Muted')
      .expect(badgeWithVariant('destructive'))
      .toHaveText('Failed')
      .expect(badgeWithVariant('outline'))
      .toHaveText('Draft')
      .expect(HtmlLocator.role('status', { name: '3 unread' }))
      .toHaveText('3')
      .expect(HtmlLocator.role('status', { name: '3 unread' }))
      .toHaveAttribute('aria-live', 'polite')
      .expect(badgeWithVariant('secondary'))
      .toHaveAttribute('tabindex', false)
      .expect(HtmlLocator.role('button', { name: 'Online' }))
      .toBeAbsent()
      .keydown(HtmlLocator.role('button', { name: 'After' }), 'Enter')
      .expect(Locator.testId('last'))
      .toHaveText('after')
      .keydown(HtmlLocator.role('button', { name: 'After' }), 'Escape')
      .expectIgnored()
      .expect(Locator.testId('last'))
      .toHaveText('after')
  }).pipe(Effect.scoped, Effect.runSync)
})
