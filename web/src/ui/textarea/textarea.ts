import * as Schema from 'effect/Schema'
import { UiSchema, type View } from 'effect/ui'
import { Html } from 'effect/ui/html'

import { view as labelView } from '../label/label'
import './textarea.css'

export type ViewConfig<Message> = Readonly<{
  id: string
  value: string
  onInput: (value: string) => Message
  placeholder?: string
  name?: string
  describedBy?: string
  errorId?: string
  ariaLabel?: string
  rows?: number
  isDisabled?: boolean
  isReadOnly?: boolean
  isInvalid?: boolean
  isRequired?: boolean
}>

const mirrorValue = (value: string): string => `${value}\n`

export const view = <Message>(
  config: ViewConfig<Message>,
  h: Html.H<Message>,
): View.Content<Message> =>
  h.div
    .class('ui-textarea-grow')
    .attr('data-value', mirrorValue(config.value))
    .children(
      h.textarea
        .class('ui-textarea')
        .attrs({
          id: config.id,
          rows: String(config.rows === undefined ? 1 : config.rows),
          readonly: config.isReadOnly === true ? '' : undefined,
          required: config.isRequired === true ? '' : undefined,
          'aria-invalid': `${config.isInvalid === true}`,
          'aria-required': `${config.isRequired === true}`,
          placeholder: config.placeholder,
          name: config.name,
          'aria-describedby': config.describedBy,
          'aria-errormessage':
            config.isInvalid === true ? config.errorId : undefined,
          'aria-label': config.ariaLabel,
        })
        .disabled(config.isDisabled === true)
        .value(config.value)
        .on('input', ({ value }) => config.onInput(value)),
    )

const Model = Schema.Struct({
  message: Schema.String,
})

const Message = UiSchema.TaggedEnum({
  UpdatedMessage: { value: Schema.String },
})

export const demo = Html.component({
  name: 'TextareaDemo',
  model: Model,
  message: Message,
}).make({
  init: () => ({ message: '' }),
  update: {
    UpdatedMessage: ($, { value }) => $.evolve({ message: value }),
  },
  view: (h, model) =>
    h.div.class('ui-textarea-demo').children(
      labelView({ htmlFor: 'ui-textarea-demo', text: 'Message' }, h),
      view(
        {
          id: 'ui-textarea-demo',
          value: model.message,
          placeholder: 'Write a message',
          onInput: value => Message.UpdatedMessage({ value }),
        },
        h,
      ),
    ),
})
