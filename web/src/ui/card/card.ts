import * as Schema from 'effect/Schema'
import { UiSchema, type View } from 'effect/ui'
import { Html } from 'effect/ui/html'
import { Button } from 'effect/ui/kit'

import './card.css'

// MODEL
const DemoModel = Schema.Struct({
  noted: Schema.Boolean,
})
type DemoModel = typeof DemoModel.Type

// MESSAGE
const DemoMessage = UiSchema.TaggedEnum({
  ClickedNote: {},
})
type DemoMessage = typeof DemoMessage.Type

export type ViewConfig = Readonly<{
  className?: string
  label?: string
}>

type ChildNode<Message> = View.Input<Message>

const classes = (base: string, extra: string | undefined): string => {
  if (extra === undefined || extra === '') {
    return base
  }
  return `${base} ${extra}`
}

/** shadcn Card root. Stateless. Compose header, content, and footer inside. */
export const view = <Message>(
  config: ViewConfig,
  children: ReadonlyArray<ChildNode<Message>>,
  h: Html.H<Message>,
): View.Content<Message> =>
  h.article
    .class(classes('ui-card', config.className))
    .attrs({
      'aria-label': config.label,
      'data-slot': 'card',
    })
    .children(...children)

export const header = <Message>(
  config: ViewConfig,
  children: ReadonlyArray<ChildNode<Message>>,
  h: Html.H<Message>,
): View.Content<Message> =>
  h.header
    .class(classes('ui-card-header', config.className))
    .attrs({
      'aria-label': config.label,
      'data-slot': 'card-header',
    })
    .children(...children)

export const title = <Message>(
  config: ViewConfig,
  children: ReadonlyArray<ChildNode<Message>>,
  h: Html.H<Message>,
): View.Content<Message> =>
  h.h3
    .class(classes('ui-card-title', config.className))
    .attrs({
      'aria-label': config.label,
      'data-slot': 'card-title',
    })
    .children(...children)

export const description = <Message>(
  config: ViewConfig,
  children: ReadonlyArray<ChildNode<Message>>,
  h: Html.H<Message>,
): View.Content<Message> =>
  h.p
    .class(classes('ui-card-description', config.className))
    .attrs({
      'aria-label': config.label,
      'data-slot': 'card-description',
    })
    .children(...children)

export const action = <Message>(
  config: ViewConfig,
  children: ReadonlyArray<ChildNode<Message>>,
  h: Html.H<Message>,
): View.Content<Message> =>
  h.div
    .class(classes('ui-card-action', config.className))
    .attrs({
      'aria-label': config.label,
      'data-slot': 'card-action',
    })
    .children(...children)

export const content = <Message>(
  config: ViewConfig,
  children: ReadonlyArray<ChildNode<Message>>,
  h: Html.H<Message>,
): View.Content<Message> =>
  h.div
    .class(classes('ui-card-content', config.className))
    .attrs({
      'aria-label': config.label,
      'data-slot': 'card-content',
    })
    .children(...children)

export const footer = <Message>(
  config: ViewConfig,
  children: ReadonlyArray<ChildNode<Message>>,
  h: Html.H<Message>,
): View.Content<Message> =>
  h.footer
    .class(classes('ui-card-footer', config.className))
    .attrs({
      'aria-label': config.label,
      'data-slot': 'card-footer',
    })
    .children(...children)

const demoBody = (
  model: DemoModel,
  h: Html.H<DemoMessage>,
): View.Content<DemoMessage> =>
  view(
    { label: 'Billing question' },
    [
      header(
        {},
        [
          title({}, ['Billing question'], h),
          description({}, ['Ada asked about invoice 1042.'], h),
          action(
            {},
            [
              Button(h, {
                props: { disabled: model.noted },
                onPress: DemoMessage.ClickedNote(),
              })
                .class('ui-card-button')
                .children(model.noted ? 'Noted' : 'Note'),
            ],
            h,
          ),
        ],
        h,
      ),
      content({}, ['Opened from the saved chat.'], h),
      footer({}, [model.noted ? 'Noted' : 'New'], h),
    ],
    h,
  )

export const DemoComponent = Html.component({
  name: 'CardDemo',
  model: DemoModel,
  message: DemoMessage,
}).make({
  init: () => ({ noted: false }),
  update: {
    ClickedNote: $ => $.evolve({ noted: true }),
  },
  view: (h, model) => demoBody(model, h),
})

/** Static gallery snapshot of the card demo. Mount DemoComponent to click it. */
export const demo = (h: Html.H<DemoMessage>): View.Content<DemoMessage> =>
  demoBody({ noted: false }, h)
