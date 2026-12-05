import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'
import { Html } from 'effect/ui/html'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { test } from 'vitest'

import { demo } from './spinner'

const Model = Schema.Struct({
  last: Schema.String,
})

const Message = UiSchema.TaggedEnum({
  PressedAfter: {},
})

const Harness = Html.component({
  name: 'SpinnerHarness',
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

test('spinners announce loading and ignore keys', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(Harness, {})
    s.expect(Locator.className('ui-spinner'))
      .toHaveCount(3)
      .expect(HtmlLocator.role('status', { name: 'Loading' }))
      .toHaveAttributes({
        'aria-live': 'polite',
        tabindex: false,
      })
      .expect(HtmlLocator.role('status', { name: 'Sending' }))
      .toExist()
      .expect(
        Locator.inside(
          HtmlLocator.role('status', { name: 'Loading' }),
          Locator.className('ui-spinner-graphic'),
        ),
      )
      .toHaveAttribute('aria-hidden', 'true')
      .keydown(HtmlLocator.role('button', { name: 'After' }), 'Enter')
      .expect(Locator.testId('last'))
      .toHaveText('after')
      .keydown(HtmlLocator.role('button', { name: 'After' }), 'Escape')
      .expectIgnored()
      .expect(Locator.testId('last'))
      .toHaveText('after')
  }).pipe(Effect.scoped, Effect.runSync)
})
