/** The parts the settings' panels are made of: buttons, fields, notes. */
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Message } from './message'
import { TYPE } from './settingsParts'
import { t } from './words'

type H = Html.H<Message>

const button =
  'min-h-11 cursor-pointer rounded-tg-button border-0 bg-transparent px-3 py-2 text-[15px] font-semibold case-tg-action tracking-tg-action hover:bg-tg-hover disabled:cursor-default disabled:opacity-50'

/** A text button; `name` where the text alone does not say what it is for. */
export const panelButton = (
  label: string,
  message: Message,
  disabled: boolean,
  h: H,
  name?: string,
) =>
  h.button
    .class(`${button} ${TYPE.accent}`)
    .attrs({
      type: 'button',
      ...(name === undefined ? {} : { 'aria-label': name }),
    })
    .disabled(disabled)
    .on('click', message)
    .children(label)

/** One that takes something away. */
export const dangerButton = (
  label: string,
  message: Message,
  disabled: boolean,
  h: H,
  name?: string,
) =>
  h.button
    .class(`${button} ${TYPE.danger}`)
    .attrs({
      type: 'button',
      ...(name === undefined ? {} : { 'aria-label': name }),
    })
    .disabled(disabled)
    .on('click', message)
    .children(label)

/** What went wrong, read out. */
export const panelNote = (note: string, h: H) =>
  note === ''
    ? null
    : h.p
        .key('note')
        .class(`m-0 text-[14px] break-words ${TYPE.danger}`)
        .attr('role', 'alert')
        .children(note)

/** A line of explanation. */
export const panelHint = (text: string, h: H) =>
  h.p.class('m-0 text-[13px] break-words text-tg-muted').children(text)

export const panelLoading = (h: H) =>
  h.p
    .key('loading')
    .class('m-0 text-[14px] text-tg-muted')
    .children(t('Loading…'))

export const panelHeading = (text: string, h: H) =>
  h.h3.class(`m-0 mt-2 ${TYPE.heading} ${TYPE.accent}`).children(text)

/** A one-line field with its label. */
export const panelField = (
  field: {
    readonly label: string
    readonly value: string
    readonly type?: 'text' | 'password' | 'email' | 'number'
    readonly placeholder?: string
    readonly autocomplete?: string
    readonly disabled?: boolean
    // The phone's number keys.
    readonly numeric?: boolean
  },
  written: (value: string) => Message,
  h: H,
) =>
  h.label.class('flex flex-col gap-1 text-[13px] text-tg-muted').children(
    field.label,
    h.input
      .class(
        'block w-full rounded-tg-field border-2 border-tg-border bg-transparent px-3 py-2 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary',
      )
      .attrs({
        type: field.type ?? 'text',
        placeholder: field.placeholder ?? '',
        autocomplete: field.autocomplete ?? 'off',
        spellcheck: 'false',
        ...(field.numeric === true ? { inputmode: 'numeric' } : {}),
      })
      .disabled(field.disabled ?? false)
      .value(field.value)
      .on('input', ({ value }) => written(value)),
  )

/** Cancel and what the form is for, at its end. */
export const panelActions = (buttons: View.Input<Message>, h: H) =>
  h.div.class('flex flex-wrap justify-end gap-1').children(buttons)

/** One of several, as a drop-down list. */
export const panelSelect = (
  field: {
    readonly label: string
    readonly value: string
    readonly options: ReadonlyArray<readonly [value: string, name: string]>
    readonly disabled?: boolean
  },
  chosen: (value: string) => Message,
  h: H,
) =>
  h.label.class('flex items-center justify-between gap-3 text-[15px]').children(
    field.label,
    h.select
      .class(
        'max-w-[60%] cursor-pointer rounded-tg-field border-2 border-tg-border bg-tg-panel px-2 py-1.5 text-[15px] text-tg-text outline-none focus:border-tg-primary',
      )
      .attrs({ 'aria-label': field.label })
      .disabled(field.disabled ?? false)
      .on('change', ({ value }) => chosen(value))
      .children(
        field.options.map(([value, name]) =>
          h.option
            .key(value)
            .attrs({ value })
            .prop('selected', value === field.value)
            .children(name),
        ),
      ),
  )
