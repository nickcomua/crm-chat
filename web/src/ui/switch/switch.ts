import * as Schema from 'effect/Schema'
import { UiSchema, type View } from 'effect/ui'
import { Html } from 'effect/ui/html'

import { view as labelView } from '../label/label'
import './switch.css'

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
  isRequired?: boolean
}>

const labelElementId = (id: string): string => `${id}-label`

export const view = <Message>(
  config: ViewConfig<Message>,
  h: Html.H<Message>,
): View.Content<Message> => {
  const isDisabled = config.isDisabled === true
  const isReadOnly = config.isReadOnly === true
  const isInteractive = isDisabled === false && isReadOnly === false
  const toggled = config.isChecked === false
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
    .class('ui-switch-control')
    .attrs({
      id: config.id,
      type: 'button',
      role: 'switch',
      'aria-checked': `${config.isChecked}`,
      'aria-required': `${config.isRequired === true}`,
      'data-state': config.isChecked ? 'checked' : 'unchecked',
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
    .children(h.span.class('ui-switch-thumb').attr('aria-hidden', 'true'))
  const control = isInteractive
    ? baseControl.on('click', config.onToggle(toggled))
    : baseControl
  return h.div.class('ui-switch').children(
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
  notifications: Schema.Boolean,
  locked: Schema.Boolean,
})

const Message = UiSchema.TaggedEnum({
  ToggledNotifications: { isChecked: Schema.Boolean },
})

export const demo = Html.component({
  name: 'SwitchDemo',
  model: Model,
  message: Message,
}).make({
  init: () => ({ notifications: false, locked: true }),
  update: {
    ToggledNotifications: ($, { isChecked }) =>
      $.evolve({ notifications: isChecked }),
  },
  view: (h, model) =>
    h.div.class('ui-switch-demo').children(
      view(
        {
          id: 'notifications',
          label: 'Notifications',
          isChecked: model.notifications,
          name: 'notifications',
          onToggle: isChecked => Message.ToggledNotifications({ isChecked }),
        },
        h,
      ),
      view(
        {
          id: 'locked-notifications',
          label: 'Locked notifications',
          isChecked: model.locked,
          isReadOnly: true,
          onToggle: isChecked => Message.ToggledNotifications({ isChecked }),
        },
        h,
      ),
      view(
        {
          id: 'disabled-notifications',
          label: 'Disabled notifications',
          isChecked: false,
          isDisabled: true,
          onToggle: isChecked => Message.ToggledNotifications({ isChecked }),
        },
        h,
      ),
    ),
})
