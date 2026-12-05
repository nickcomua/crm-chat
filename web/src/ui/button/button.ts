import './button.css'

import * as Schema from 'effect/Schema'
import { UiSchema, type View } from 'effect/ui'
import { Html } from 'effect/ui/html'

import { view as spinnerView } from '../spinner/spinner'

export type ButtonVariant =
  | 'default'
  | 'secondary'
  | 'ghost'
  | 'destructive'
  | 'link'

export type ButtonSize = 'sm' | 'default' | 'lg' | 'icon'

export type ButtonType = 'button' | 'submit' | 'reset'

export type ButtonConfig<Message> = {
  readonly label: string
  readonly onPress: Message
  readonly variant?: ButtonVariant
  readonly size?: ButtonSize
  readonly buttonType?: ButtonType
  readonly isDisabled?: boolean
  readonly isLoading?: boolean
  readonly icon?: (h: Html.H<Message>) => View.Content<Message>
}

const activationMessage = <Message>(
  onPress: Message,
  event: Html.KeyPayload,
): Message | undefined => {
  if (event.ctrl || event.alt || event.meta) {
    return undefined
  }
  if (event.key === 'Enter' || event.key === ' ') {
    return onPress
  }
  return undefined
}

const graphicChildren = <Message>(
  config: ButtonConfig<Message>,
  isLoading: boolean,
  size: ButtonSize,
  h: Html.H<Message>,
): ReadonlyArray<View.Input<Message>> => {
  if (isLoading) {
    return [spinnerView({ isDecorative: true }, h)]
  }
  const drawn = config.icon?.(h)
  if (drawn !== undefined && drawn !== null) {
    return [
      h.span.class('ui-button-graphic').attr('aria-hidden', 'true').children(drawn),
    ]
  }
  if (size === 'icon') {
    const mark = Array.from(config.label)[0] ?? '•'
    return [
      h.span.class('ui-button-graphic').attr('aria-hidden', 'true').children(mark),
    ]
  }
  return []
}

export const view = <Message>(
  config: ButtonConfig<Message>,
  h: Html.H<Message>,
): View.Content<Message> => {
  const variant = config.variant ?? 'default'
  const size = config.size ?? 'default'
  const buttonType = config.buttonType ?? 'button'
  const isLoading = config.isLoading ?? false
  const isDisabled = config.isDisabled ?? false
  const isInactive = isDisabled || isLoading
  const labelChildren =
    size === 'icon'
      ? []
      : [h.span.class('ui-button-label').children(config.label)]
  let button = h.button
    .class('ui-button')
    .attrs({
      type: buttonType,
      'data-variant': variant,
      'data-size': size,
      'data-loading': isLoading ? 'true' : 'false',
      'aria-label': size === 'icon' ? config.label : undefined,
      'aria-busy': isLoading ? 'true' : undefined,
      'aria-disabled': isInactive ? 'true' : undefined,
    })
    .disabled(isDisabled)
  if (!isInactive) {
    button = button.on('click', config.onPress)
    if (buttonType === 'button') {
      button = button.on(
        'keydown',
        event => activationMessage(config.onPress, event),
        { preventDefault: true },
      )
    }
  }
  return button.children(
    ...graphicChildren(config, isLoading, size, h),
    ...labelChildren,
  )
}

export const DemoModel = Schema.Struct({
  presses: Schema.Number,
  last: Schema.String,
  publish: Schema.Literals(['Idle', 'Loading']),
})
export type DemoModel = typeof DemoModel.Type

export const DemoMessage = UiSchema.TaggedEnum({
  Pressed: { name: Schema.String },
})
export type DemoMessage = typeof DemoMessage.Type

export const initialDemoModel: DemoModel = {
  presses: 0,
  last: 'idle',
  publish: 'Idle',
}

const closeIcon = (h: Html.H<DemoMessage>): View.Content<DemoMessage> =>
  h.svg
    .attrs({
      viewBox: '0 0 24 24',
      width: '1.1em',
      height: '1.1em',
      fill: 'none',
      stroke: 'currentColor',
      'stroke-width': '2',
      'stroke-linecap': 'round',
      'aria-hidden': 'true',
    })
    .children(
      h.path.attrs({ d: 'M6 6 L18 18', stroke: 'currentColor' }),
      h.path.attrs({ d: 'M18 6 L6 18', stroke: 'currentColor' }),
    )

const press = (name: string): DemoMessage => DemoMessage.Pressed({ name })

export const demo = (model: DemoModel, h: Html.H<DemoMessage>): View.Content<DemoMessage> =>
  h.div
    .class('ui-button-demo')
    .children(
      view({ label: 'Save', onPress: press('Save') }, h),
      view(
        { label: 'Archive', onPress: press('Archive'), variant: 'secondary' },
        h,
      ),
      view({ label: 'More', onPress: press('More'), variant: 'ghost' }, h),
      view(
        {
          label: 'Delete',
          onPress: press('Delete'),
          variant: 'destructive',
        },
        h,
      ),
      view(
        { label: 'Learn more', onPress: press('Learn more'), variant: 'link' },
        h,
      ),
      view({ label: 'Pin', onPress: press('Pin'), size: 'sm' }, h),
      view({ label: 'Send', onPress: press('Send'), size: 'lg' }, h),
      view(
        {
          label: 'Close',
          onPress: press('Close'),
          size: 'icon',
          icon: closeIcon,
        },
        h,
      ),
      view({ label: 'Mute', onPress: press('Mute'), isDisabled: true }, h),
      view(
        { label: 'Publishing', onPress: press('Publishing'), isLoading: true },
        h,
      ),
      view(
        {
          label: 'Publish',
          onPress: press('Publish'),
          isLoading: model.publish === 'Loading',
        },
        h,
      ),
      view(
        {
          label: 'Post',
          onPress: press('Post'),
          buttonType: 'submit',
        },
        h,
      ),
      h.span
        .attrs({ role: 'status', 'aria-live': 'polite' })
        .children(`${model.last}:${model.presses}`),
    )

export const DemoComponent = Html.component({
  name: 'ButtonDemo',
  model: DemoModel,
  message: DemoMessage,
}).make({
  init: () => initialDemoModel,
  update: {
    Pressed: ($, { name }) =>
      $.evolve({
        presses: $.model.presses + 1,
        last: name,
        publish: name === 'Publish' ? 'Loading' : $.model.publish,
      }),
  },
  view: (h, model) => demo(model, h),
})
