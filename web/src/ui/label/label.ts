import * as Schema from 'effect/Schema'
import { UiSchema, type View } from 'effect/ui'
import { Html } from 'effect/ui/html'

import './label.css'

export type ViewConfig = Readonly<{
  htmlFor: string
  text: string
  id?: string
  isDisabled?: boolean
}>

export const view = <Message>(
  config: ViewConfig,
  h: Html.H<Message>,
): View.Content<Message> =>
  h.label
    .class('ui-label')
    .attrs({
      for: config.htmlFor,
      id: config.id,
      'data-disabled': config.isDisabled === true ? '' : undefined,
    })
    .children(config.text)

const Model = Schema.Struct({
  value: Schema.String,
})

const Message = UiSchema.TaggedEnum({
  UpdatedValue: { value: Schema.String },
})

export const DemoComponent = Html.component({
  name: 'LabelDemo',
  model: Model,
  message: Message,
}).make({
  init: () => ({ value: '' }),
  update: {
    UpdatedValue: ($, { value }) => $.evolve({ value }),
  },
  view: (h, model) =>
    h.div
      .class('ui-label-demo')
      .children(
        view({ htmlFor: 'ui-label-demo', text: 'Display name' }, h),
        h.input
          .class('ui-label-demo-input')
          .attrs({
            id: 'ui-label-demo',
            type: 'text',
            placeholder: 'Your name',
          })
          .prop('value', model.value)
          .on('input', ({ value }) => Message.UpdatedValue({ value })),
      ),
})
