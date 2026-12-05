import * as Array from 'effect/Array'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { UiSchema, type View } from 'effect/ui'
import { Html } from 'effect/ui/html'

import { view as inputView } from '../input/input'
import { view as labelView } from '../label/label'
import './formField.css'

export type FieldControl = Readonly<{
  id: string
  labelId: string
  descriptionId: string
  errorId: string
  isInvalid: boolean
  isDisabled: boolean
  describedBy: Option.Option<string>
}>

export type ViewConfig<Message> = Readonly<{
  id: string
  label: string
  error: Option.Option<string>
  control: (field: FieldControl) => View.Content<Message>
  description?: string
  isDisabled?: boolean
}>

const labelElementId = (id: string): string => `${id}-label`
const descriptionElementId = (id: string): string => `${id}-description`
const errorElementId = (id: string): string => `${id}-error`

const describedByFor = (
  id: string,
  description: string | undefined,
  error: Option.Option<string>,
): Option.Option<string> => {
  const withDescription: ReadonlyArray<string> =
    description === undefined ? [] : [descriptionElementId(id)]
  const withError: ReadonlyArray<string> = Option.match(error, {
    onNone: () => [],
    onSome: () => [errorElementId(id)],
  })
  return Array.match(Array.appendAll(withDescription, withError), {
    onEmpty: () => Option.none(),
    onNonEmpty: ids => Option.some(Array.join(ids, ' ')),
  })
}

export const view = <Message>(
  config: ViewConfig<Message>,
  h: Html.H<Message>,
): View.Content<Message> => {
  const isInvalid = Option.isSome(config.error)
  const field: FieldControl = {
    id: config.id,
    labelId: labelElementId(config.id),
    descriptionId: descriptionElementId(config.id),
    errorId: errorElementId(config.id),
    isInvalid,
    isDisabled: config.isDisabled === true,
    describedBy: describedByFor(config.id, config.description, config.error),
  }
  return h.div
    .class('ui-field')
    .attr('data-invalid', isInvalid ? '' : undefined)
    .children(
      labelView(
        {
          htmlFor: config.id,
          id: field.labelId,
          text: config.label,
          isDisabled: field.isDisabled,
        },
        h,
      ),
      config.control(field),
      config.description === undefined
        ? undefined
        : h.p
            .class('ui-field-description')
            .attr('id', field.descriptionId)
            .children(config.description),
      Option.match(config.error, {
        onNone: () => undefined,
        onSome: text =>
          h.p
            .class('ui-field-error')
            .attrs({ id: field.errorId, role: 'alert' })
            .children(text),
      }),
    )
}

const Model = Schema.Struct({
  value: Schema.String,
  error: Schema.Option(Schema.String),
})

const Message = UiSchema.TaggedEnum({
  UpdatedName: { value: Schema.String },
  ClickedClear: {},
})

const errorFor = (value: string): Option.Option<string> => {
  if (value === '') {
    return Option.some('Name is required')
  }
  return Option.none()
}

export const demo = Html.component({
  name: 'FormFieldDemo',
  model: Model,
  message: Message,
}).make({
  init: () => ({
    value: '',
    error: Option.some('Name is required'),
  }),
  update: {
    UpdatedName: ($, { value }) =>
      $.evolve({
        value,
        error: errorFor(value),
      }),
    ClickedClear: $ =>
      $.evolve({
        value: '',
        error: Option.some('Name is required'),
      }),
  },
  view: (h, model) =>
    h.div.class('ui-field-demo').children(
      view(
        {
          id: 'display-name',
          label: 'Display name',
          description: 'Shown on your profile',
          error: model.error,
          control: field =>
            inputView(
              {
                id: field.id,
                value: model.value,
                placeholder: 'Your name',
                isInvalid: field.isInvalid,
                isDisabled: field.isDisabled,
                onInput: value => Message.UpdatedName({ value }),
                ...(Option.isSome(field.describedBy)
                  ? { describedBy: field.describedBy.value }
                  : {}),
                ...(field.isInvalid ? { errorId: field.errorId } : {}),
              },
              h,
            ),
        },
        h,
      ),
      h.button
        .attr('type', 'button')
        .on('click', Message.ClickedClear())
        .children('Clear name'),
    ),
})
