import * as Effect from 'effect/Effect'
import * as Schema from 'effect/Schema'
import { UiSchema } from 'effect/ui'
import { Html } from 'effect/ui/html'
import { HtmlLocator, HtmlScene } from 'effect/ui/html/testing'
import { Locator } from 'effect/ui/testing'
import { test } from 'vitest'

import { demo, view as separatorView } from './separator'

const Model = Schema.Struct({
  last: Schema.String,
})

const Message = UiSchema.TaggedEnum({
  PressedAfter: {},
})

const after = (h: Html.H<typeof Message.Type>, model: typeof Model.Type) => [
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
]

const DemoHarness = Html.component({
  name: 'SeparatorDemoHarness',
  model: Model,
  message: Message,
}).make({
  init: () => ({ last: 'idle' }),
  update: {
    PressedAfter: $ => $.evolve({ last: 'after' }),
  },
  view: (h, model) => h.div.children(demo(h), ...after(h, model)),
})

const HorizontalHarness = Html.component({
  name: 'SeparatorHorizontalHarness',
  model: Model,
  message: Message,
}).make({
  init: () => ({ last: 'idle' }),
  update: {
    PressedAfter: $ => $.evolve({ last: 'after' }),
  },
  view: (h, model) =>
    h.div.children(
      separatorView({ isDecorative: false }, h),
      ...after(h, model),
    ),
})

test('decorative separators are hidden and semantic ones expose orientation', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(DemoHarness, {})
    s.expect(
      Locator.and(
        Locator.className('ui-separator'),
        Locator.attr('aria-hidden', 'true'),
      ),
    )
      .toHaveAttribute('data-orientation', 'horizontal')
      .expect(HtmlLocator.role('separator'))
      .toHaveAttributes({
        'aria-orientation': 'vertical',
        tabindex: false,
        'aria-hidden': false,
      })
      .keydown(HtmlLocator.role('button', { name: 'After' }), ' ')
      .expect(Locator.testId('last'))
      .toHaveText('after')
  }).pipe(Effect.scoped, Effect.runSync)
})

test('a semantic horizontal separator is exposed to assistive tech and skipped by Tab', () => {
  Effect.gen(function* () {
    const s = yield* HtmlScene.make(HorizontalHarness, {})
    s.expect(HtmlLocator.role('separator'))
      .toHaveAttributes({
        'aria-orientation': 'horizontal',
        tabindex: false,
      })
      .keydown(HtmlLocator.role('button', { name: 'After' }), 'Enter')
      .expect(Locator.testId('last'))
      .toHaveText('after')
  }).pipe(Effect.scoped, Effect.runSync)
})
