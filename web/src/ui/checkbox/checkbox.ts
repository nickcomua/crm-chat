import * as Schema from 'effect/Schema'
import { UiSchema, type View } from 'effect/ui'
import { Html } from 'effect/ui/html'

import { view as labelView } from '../label/label'
import './checkbox.css'

export type CheckedState = 'checked' | 'unchecked' | 'indeterminate'

export const checkedState = (
  isChecked: boolean,
  isIndeterminate: boolean,
): CheckedState => {
  if (isIndeterminate) {
    return 'indeterminate'
  }
  if (isChecked) {
    return 'checked'
  }
  return 'unchecked'
}

export const nextChecked = (
  isChecked: boolean,
  isIndeterminate: boolean,
): boolean => isIndeterminate || isChecked === false

export type ViewConfig<Message> = Readonly<{
  id: string
  isChecked: boolean
  onToggle: (isChecked: boolean) => Message
  label?: string
  ariaLabel?: string
  describedBy?: string
  name?: string
  value?: string
  isDisabled?: boolean
  isReadOnly?: boolean
  isIndeterminate?: boolean
  isRequired?: boolean
}>

const labelElementId = (id: string): string => `${id}-label`

export const view = <Message>(
  config: ViewConfig<Message>,
  h: Html.H<Message>,
): View.Content<Message> => {
  const isDisabled = config.isDisabled === true
  const isReadOnly = config.isReadOnly === true
  const isIndeterminate = config.isIndeterminate === true
  const isInteractive = isDisabled === false && isReadOnly === false
  const state = checkedState(config.isChecked, isIndeterminate)
  const toggled = nextChecked(config.isChecked, isIndeterminate)
  const onKeyDown = ({ key }: Html.KeyPayload): Message | undefined => {
    if (isInteractive === false) {
      return undefined
    }
    if (key === ' ' || key === 'Enter') {
      return config.onToggle(toggled)
    }
    return undefined
  }
  const baseControl = h.button
    .class('ui-checkbox-control')
    .attrs({
      id: config.id,
      type: 'button',
      role: 'checkbox',
      'aria-checked': isIndeterminate ? 'mixed' : `${config.isChecked}`,
      'aria-required': `${config.isRequired === true}`,
      'data-state': state,
      'aria-readonly': isReadOnly ? 'true' : undefined,
      'data-readonly': isReadOnly ? '' : undefined,
      'aria-labelledby':
        config.label === undefined ? undefined : labelElementId(config.id),
      'aria-label':
        config.ariaLabel !== undefined && config.label === undefined
          ? config.ariaLabel
          : undefined,
      'aria-describedby': config.describedBy,
    })
    .disabled(isDisabled)
    .on('keydown', onKeyDown, { preventDefault: true })
    .children(
      h.span.class('ui-checkbox-indicator').attr('aria-hidden', 'true'),
    )
  const control = isInteractive
    ? baseControl.on('click', config.onToggle(toggled))
    : baseControl
  return h.div.class('ui-checkbox').children(
    control,
    config.label === undefined
      ? undefined
      : labelView(
          {
            htmlFor: config.id,
            id: labelElementId(config.id),
            text: config.label,
            isDisabled,
          },
          h,
        ),
    config.name === undefined || config.isChecked === false
      ? undefined
      : h.input
          .attrs({
            type: 'hidden',
            name: config.name,
          })
          .value(config.value === undefined ? 'on' : config.value),
  )
}

const Model = Schema.Struct({
  accepted: Schema.Boolean,
  partial: Schema.Boolean,
  partialIndeterminate: Schema.Boolean,
  locked: Schema.Boolean,
})

const Message = UiSchema.TaggedEnum({
  ToggledAccepted: { isChecked: Schema.Boolean },
  ToggledPartial: { isChecked: Schema.Boolean },
})

export const demo = Html.component({
  name: 'CheckboxDemo',
  model: Model,
  message: Message,
}).make({
  init: () => ({
    accepted: false,
    partial: false,
    partialIndeterminate: true,
    locked: true,
  }),
  update: {
    ToggledAccepted: ($, { isChecked }) => $.evolve({ accepted: isChecked }),
    ToggledPartial: ($, { isChecked }) =>
      $.evolve({
        partial: isChecked,
        partialIndeterminate: false,
      }),
  },
  view: (h, model) =>
    h.div.class('ui-checkbox-demo').children(
      view(
        {
          id: 'accept-terms',
          label: 'Accept terms',
          isChecked: model.accepted,
          name: 'terms',
          onToggle: isChecked => Message.ToggledAccepted({ isChecked }),
        },
        h,
      ),
      view(
        {
          id: 'partial-mail',
          label: 'Some mail',
          isChecked: model.partial,
          isIndeterminate: model.partialIndeterminate,
          onToggle: isChecked => Message.ToggledPartial({ isChecked }),
        },
        h,
      ),
      view(
        {
          id: 'locked-mail',
          label: 'Locked mail',
          isChecked: model.locked,
          isReadOnly: true,
          onToggle: isChecked => Message.ToggledAccepted({ isChecked }),
        },
        h,
      ),
      view(
        {
          id: 'disabled-mail',
          label: 'Disabled mail',
          isChecked: false,
          isDisabled: true,
          onToggle: isChecked => Message.ToggledAccepted({ isChecked }),
        },
        h,
      ),
    ),
})
