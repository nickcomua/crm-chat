// The text field of the login forms: Telegram's (loginView.ts), and those of
// the other networks (networkLogin.ts, phoneForm.ts).

import type { Html } from 'effect/ui/html'
import { Input } from 'effect/ui/kit'

import type { Model } from './main'
import type { Message } from './message'

const fieldClass =
  'w-full rounded-tg-field-lg border border-tg-border bg-transparent px-4 py-3 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary'

export const textField = (
  model: Model,
  h: Html.H<Message>,
  field: {
    readonly id: string
    readonly label: string
    readonly value: string
    readonly placeholder: string
    readonly type?: 'password' | 'tel' | 'email'
    readonly className?: string
    /** The id of what explains the field. */
    readonly describedBy?: string
    readonly onInput: (value: string) => Message
    // What Enter does: the button under the field.
    readonly onEnter: Message
  },
) =>
  Input(h, {
    props: {
      value: field.value,
      disabled: model.status === 'Busy',
    },
    onUpdate: ({ value }) => field.onInput(value),
  })
    .id(field.id)
    .class(field.className ?? fieldClass)
    .attrs({
      placeholder: field.placeholder,
      'aria-label': field.label,
      // Takes the focus once it shows (pageFocus.ts).
      'data-first-field': '',
      ...(field.type === undefined ? {} : { type: field.type }),
      ...(field.type === 'tel' ? { autocomplete: 'tel-national' } : {}),
      ...(field.describedBy === undefined
        ? {}
        : { 'aria-describedby': field.describedBy }),
    })
    .on('keydown', ({ key }) => (key === 'Enter' ? field.onEnter : undefined))
