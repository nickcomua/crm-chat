import * as Schema from 'effect/Schema'
import { UiSchema, type View } from 'effect/ui'
import { Html } from 'effect/ui/html'

import './input.css'

export type InputType =
  | 'text'
  | 'password'
  | 'email'
  | 'tel'
  | 'url'
  | 'search'
  | 'number'

export type ViewConfig<Message> = Readonly<{
  id: string
  value: string
  onInput: (value: string) => Message
  type?: InputType
  placeholder?: string
  name?: string
  autoComplete?: string
  describedBy?: string
  errorId?: string
  ariaLabel?: string
  isDisabled?: boolean
  isReadOnly?: boolean
  isInvalid?: boolean
  isRequired?: boolean
  isAutofocus?: boolean
}>

export const view = <Message>(
  config: ViewConfig<Message>,
  h: Html.H<Message>,
): View.Content<Message> =>
  h.input
    .class('ui-input')
    .attrs({
      id: config.id,
      type: config.type === undefined ? 'text' : config.type,
      readonly: config.isReadOnly === true ? '' : undefined,
      required: config.isRequired === true ? '' : undefined,
      'aria-invalid': `${config.isInvalid === true}`,
      'aria-required': `${config.isRequired === true}`,
      placeholder: config.placeholder,
      name: config.name,
      autocomplete: config.autoComplete,
      'aria-describedby': config.describedBy,
      'aria-errormessage':
        config.isInvalid === true ? config.errorId : undefined,
      'aria-label': config.ariaLabel,
      autofocus: config.isAutofocus === true ? '' : undefined,
    })
    .disabled(config.isDisabled === true)
    .value(config.value)
    .on('input', ({ value }) => config.onInput(value))

const Model = Schema.Struct({
  name: Schema.String,
})

const Message = UiSchema.TaggedEnum({
  UpdatedName: { value: Schema.String },
})

export const demo = Html.component({
  name: 'InputDemo',
  model: Model,
  message: Message,
}).make({
  init: () => ({ name: '' }),
  update: {
    UpdatedName: ($, { value }) => $.evolve({ name: value }),
  },
  view: (h, model) =>
    h.div.class('ui-input-demo').children(
      view(
        {
          id: 'ui-input-name',
          ariaLabel: 'Display name',
          value: model.name,
          placeholder: 'Your name',
          autoComplete: 'name',
          onInput: value => Message.UpdatedName({ value }),
        },
        h,
      ),
      view(
        {
          id: 'ui-input-locked',
          ariaLabel: 'User id',
          value: '42',
          isDisabled: true,
          onInput: value => Message.UpdatedName({ value }),
        },
        h,
      ),
      view(
        {
          id: 'ui-input-email',
          ariaLabel: 'Email',
          type: 'email',
          value: 'not-an-email',
          isInvalid: true,
          errorId: 'ui-input-email-error',
          describedBy: 'ui-input-email-error',
          onInput: value => Message.UpdatedName({ value }),
        },
        h,
      ),
      h.p.attr('id', 'ui-input-email-error').children('Enter a valid email'),
    ),
})
