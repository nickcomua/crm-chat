import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'
import { Html } from 'effect/ui/html'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { test } from 'vitest'

import { demo } from './skeleton'

const Model = Schema.Struct({
  last: Schema.String,
})

const Message = UiSchema.TaggedEnum({
  PressedAfter: {},
})

const Harness = Html.component({
  name: 'SkeletonHarness',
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

const circleSkeleton = Locator.and(
  Locator.className('ui-skeleton'),
  Locator.attr('data-shape', 'circle'),
)

test('skeletons are busy placeholders and stay out of the tab order', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(Harness, {})
    s.expect(HtmlLocator.role('region', { name: 'Loading chats' }))
      .toHaveAttribute('aria-busy', 'true')
      .expect(circleSkeleton)
      .toHaveAttributes({
        'aria-hidden': 'true',
        tabindex: false,
      })
      .expect(circleSkeleton)
      .toHaveStyle({ width: '2.5rem' })
      .expect(HtmlLocator.role('status', { name: 'Loading messages' }))
      .toHaveAttributes({
        'aria-busy': 'true',
        tabindex: false,
      })
      .keydown(HtmlLocator.role('button', { name: 'After' }), 'Enter')
      .expect(Locator.testId('last'))
      .toHaveText('after')
      .keydown(HtmlLocator.role('button', { name: 'After' }), 'Escape')
      .expectIgnored()
      .expect(Locator.testId('last'))
      .toHaveText('after')
  }).pipe(Effect.scoped, Effect.runSync)
})
