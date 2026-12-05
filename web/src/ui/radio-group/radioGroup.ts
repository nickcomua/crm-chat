import * as Array from 'effect/Array'
import * as Option from 'effect/Option'
import * as Schema from 'effect/Schema'
import { Component, UiSchema, type View } from 'effect/ui'
import { Html, HtmlCommand } from 'effect/ui/html'

import { view as labelView } from '../label/label'
import './radioGroup.css'

export const Orientation = Schema.Literals(['Horizontal', 'Vertical'])
export type Orientation = typeof Orientation.Type

export const RadioOption = Schema.Struct({
  value: Schema.String,
  label: Schema.String,
  description: Schema.Option(Schema.String),
  isDisabled: Schema.Boolean,
})
export type RadioOption = typeof RadioOption.Type

export const Model = Schema.Struct({
  id: Schema.String,
  selectedValue: Schema.Option(Schema.String),
  maybeFocusedIndex: Schema.Option(Schema.Number),
})
export type Model = typeof Model.Type

export const Message = UiSchema.TaggedEnum({
  SelectedOption: {
    index: Schema.Number,
    value: Schema.String,
    focus: Schema.Boolean,
  },
  FocusedOption: { index: Schema.Number },
})
export type Message = typeof Message.Type

export const OutMessage = UiSchema.TaggedEnum({
  Selected: { value: Schema.String, index: Schema.Number },
})
export type OutMessage = typeof OutMessage.Type

export const ViewInputs = Schema.Struct({
  options: Schema.Array(RadioOption),
  ariaLabel: Schema.String,
  orientation: Orientation,
  isDisabled: Schema.Boolean,
  isReadOnly: Schema.Boolean,
  name: Schema.Option(Schema.String),
})
export type ViewInputs = typeof ViewInputs.Type

const OptionButton = Html.ref('RadioGroupOption', 'button')
const silent = () => Component.noop

export const init = (config: Readonly<{ id: string }>): Model => ({
  id: config.id,
  selectedValue: Option.none(),
  maybeFocusedIndex: Option.none(),
})

const optionElementId = (id: string, index: number): string =>
  `${id}-option-${index}`

const optionLabelId = (id: string, index: number): string =>
  `${id}-option-${index}-label`

const optionDescriptionId = (id: string, index: number): string =>
  `${id}-option-${index}-description`

const wrapIndex = (index: number, length: number): number =>
  ((index % length) + length) % length

const orientationName = (orientation: Orientation): 'horizontal' | 'vertical' =>
  orientation === 'Horizontal' ? 'horizontal' : 'vertical'

export const view = (
  model: Model,
  inputs: ViewInputs,
  h: Html.H<Message>,
): View.Content<Message> => {
  const isEnabledIndex = (index: number): boolean =>
    inputs.isDisabled === false &&
    Option.match(Array.get(inputs.options, index), {
      onNone: () => false,
      onSome: option => option.isDisabled === false,
    })
  const selectedIndex = model.selectedValue.pipe(
    Option.flatMap(value =>
      Array.findFirstIndex(inputs.options, option => option.value === value),
    ),
  )
  const selectionTabStop = selectedIndex.pipe(
    Option.filter(isEnabledIndex),
    Option.orElse(() =>
      Array.findFirstIndex(inputs.options, (_option, index) =>
        isEnabledIndex(index),
      ),
    ),
    Option.getOrElse(() => 0),
  )
  const focusedIndex = model.maybeFocusedIndex.pipe(
    Option.filter(isEnabledIndex),
    Option.getOrElse(() => selectionTabStop),
  )
  const findEnabled = (
    start: number,
    direction: 1 | -1,
  ): Option.Option<number> => {
    if (Array.isReadonlyArrayEmpty(inputs.options)) {
      return Option.none()
    }
    const candidates = Array.makeBy(inputs.options.length, step =>
      wrapIndex(start + step * direction, inputs.options.length),
    )
    return Array.findFirst(candidates, isEnabledIndex)
  }
  const navigationTarget = (
    index: number,
    key: string,
  ): Option.Option<number> => {
    if (key === 'ArrowDown' || key === 'ArrowRight') {
      return findEnabled(index + 1, 1)
    }
    if (key === 'ArrowUp' || key === 'ArrowLeft') {
      return findEnabled(index - 1, -1)
    }
    if (key === 'Home' || key === 'PageUp') {
      return findEnabled(0, 1)
    }
    if (key === 'End' || key === 'PageDown') {
      return findEnabled(inputs.options.length - 1, -1)
    }
    return Option.none()
  }
  const activation = (index: number, focus: boolean): Message | undefined =>
    Option.getOrUndefined(
      Array.get(inputs.options, index).pipe(
        Option.filter(
          option => option.isDisabled === false && inputs.isDisabled === false,
        ),
        Option.map(option =>
          Message.SelectedOption({ index, value: option.value, focus }),
        ),
      ),
    )
  const handleKeyDown =
    (index: number) =>
    ({ key }: Html.KeyPayload): Message | undefined => {
      if (key === ' ') {
        if (inputs.isReadOnly) {
          return undefined
        }
        return activation(index, true)
      }
      const maybeNext = navigationTarget(index, key)
      if (Option.isNone(maybeNext)) {
        return undefined
      }
      if (inputs.isReadOnly) {
        return Message.FocusedOption({ index: maybeNext.value })
      }
      return activation(maybeNext.value, true)
    }
  const direction = orientationName(inputs.orientation)
  const options = Array.map(inputs.options, (option, index) => {
    const isEnabled = isEnabledIndex(index)
    const isSelected = Option.match(model.selectedValue, {
      onNone: () => false,
      onSome: value => value === option.value,
    })
    let control = h.button
      .ref(OptionButton.at(String(index)))
      .id(optionElementId(model.id, index))
      .class('ui-radio-control')
      .attrs({
        type: 'button',
        role: 'radio',
        'aria-checked': isSelected ? 'true' : 'false',
        'aria-labelledby': optionLabelId(model.id, index),
        tabindex: isEnabled && index === focusedIndex ? '0' : '-1',
        'data-state': isSelected ? 'checked' : 'unchecked',
        disabled: isEnabled === false ? '' : undefined,
        'data-active': index === focusedIndex ? '' : undefined,
        'data-readonly': inputs.isReadOnly ? '' : undefined,
        'aria-describedby': Option.isSome(option.description)
          ? optionDescriptionId(model.id, index)
          : undefined,
      })
    if (isEnabled && inputs.isReadOnly === false) {
      control = control.on(
        'click',
        Message.SelectedOption({ index, value: option.value, focus: false }),
      )
    }
    if (isEnabled) {
      control = control.on('keydown', handleKeyDown(index), {
        preventDefault: true,
      })
    }
    return h.div
      .key(option.value)
      .class('ui-radio')
      .children(
        control.children(
          h.span.class('ui-radio-indicator').attr('aria-hidden', 'true'),
        ),
        h.div.class('ui-radio-copy').children(
          labelView(
            {
              htmlFor: optionElementId(model.id, index),
              id: optionLabelId(model.id, index),
              text: option.label,
              isDisabled: isEnabled === false,
            },
            h,
          ),
          Option.match(option.description, {
            onNone: () => null,
            onSome: text =>
              h.p
                .id(optionDescriptionId(model.id, index))
                .class('ui-radio-description')
                .children(text),
          }),
        ),
      )
  })
  const hidden = model.selectedValue.pipe(
    Option.flatMap(value =>
      inputs.name.pipe(
        Option.map(name =>
          h.input.attrs({ type: 'hidden', name, value }),
        ),
      ),
    ),
    Option.getOrNull,
  )
  return h.div
    .id(model.id)
    .class('ui-radio-group')
    .attrs({
      role: 'radiogroup',
      'aria-label': inputs.ariaLabel,
      'aria-orientation': direction,
      'data-orientation': direction,
      'aria-disabled': inputs.isDisabled ? 'true' : undefined,
      'data-disabled': inputs.isDisabled ? '' : undefined,
      'aria-readonly': inputs.isReadOnly ? 'true' : undefined,
      'data-readonly': inputs.isReadOnly ? '' : undefined,
    })
    .children(...options, hidden)
}

const demoOptions: ReadonlyArray<RadioOption> = [
  {
    value: 'light',
    label: 'Light',
    description: Option.some('Bright background'),
    isDisabled: false,
  },
  {
    value: 'system',
    label: 'System',
    description: Option.some('Follows the device'),
    isDisabled: true,
  },
  {
    value: 'dark',
    label: 'Dark',
    description: Option.none(),
    isDisabled: false,
  },
]

export const DemoConfig = Schema.Struct({
  orientation: Orientation,
  isDisabled: Schema.Boolean,
  isReadOnly: Schema.Boolean,
})
export type DemoConfig = typeof DemoConfig.Type

const defaultDemoConfig: DemoConfig = {
  orientation: 'Vertical',
  isDisabled: false,
  isReadOnly: false,
}

const inputsFor = (config: DemoConfig): ViewInputs => ({
  options: demoOptions,
  ariaLabel: 'Theme',
  orientation: config.orientation,
  isDisabled: config.isDisabled,
  isReadOnly: config.isReadOnly,
  name: Option.some('theme'),
})

export const RadioGroupDemo = Html.component({
  name: 'RadioGroupDemo',
  props: DemoConfig,
  model: Model,
  message: Message,
  events: OutMessage,
}).make({
  init: () => init({ id: 'ui-radio-demo' }),
  update: {
    SelectedOption: ($, { index, value, focus }) => {
      const next = $.evolve({
        selectedValue: Option.some(value),
        maybeFocusedIndex: Option.none(),
      }).emit(OutMessage.Selected({ value, index }))
      return focus
        ? next.run(
            HtmlCommand.focus(OptionButton.at(String(index)), silent, {
              preventScroll: true,
            }),
          )
        : next
    },
    FocusedOption: ($, { index }) =>
      $.evolve({ maybeFocusedIndex: Option.some(index) }).run(
        HtmlCommand.focus(OptionButton.at(String(index)), silent, {
          preventScroll: true,
        }),
      ),
  },
  view: (h, model) =>
    h.div.class('ui-radio-demo').children(view(model, inputsFor(h.props), h)),
})

export const demo = (config: DemoConfig = defaultDemoConfig) => ({
  component: RadioGroupDemo,
  props: config,
})
