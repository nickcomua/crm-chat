// What the login forms are made of: Telegram's (loginView.ts), and those of
// the networks that take a phone number (networkLogin.ts).

import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import type { Html } from 'effect/ui/html'
import { Input } from 'effect/ui/kit'

import {
  countries,
  countryByIso,
  countryName,
  defaultCountryIso,
  dialFor,
} from './countries'
import { countryFlag } from './flag'
import type { Model } from './main'
import { Message } from './message'
import { t } from './words'

const fieldClass =
  'w-full rounded-tg-field-lg border border-tg-border bg-transparent px-4 py-3 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary'

const inlineFieldClass =
  'w-full min-w-0 flex-1 rounded-tg-field-lg border-0 bg-transparent px-4 py-3 text-[16px] text-tg-text outline-none placeholder:text-tg-muted'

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
    })
    .on('keydown', ({ key }) => (key === 'Enter' ? field.onEnter : undefined))

const selectedCountry = (model: Model) =>
  Option.getOrElse(countryByIso(model.countryIso), () =>
    Option.getOrElse(countryByIso(defaultCountryIso), () => countries[0]!),
  )

export const countryPicker = (model: Model, h: Html.H<Message>) => {
  const country = selectedCountry(model)
  return h.div.class('relative w-full').children(
    h.button
      .class(
        'flex w-full items-center gap-3 rounded-tg-field-lg border border-tg-border p-3 text-left text-[16px]',
      )
      .attrs({
        type: 'button',
        'aria-label': t('Country'),
        'aria-expanded': `${model.countryOpen}`,
      })
      .disabled(model.status === 'Busy')
      .on('click', Message.ClickedCountry())
      .children(
        countryFlag(h, country),
        h.span
          .class('min-w-0 flex-1 truncate text-left')
          .children(countryName(country)),
        h.span.class('text-tg-muted').attr('aria-hidden', 'true').children('▾'),
      ),
    model.countryOpen
      ? h.div
          .class(
            'absolute left-0 right-0 top-full z-20 mt-1 max-h-64 overflow-y-auto rounded-tg-menu bg-tg-menu px-0 py-1 text-tg-text shadow-tg-menu backdrop-blur-[12px]',
          )
          .attrs({ role: 'listbox', 'aria-label': t('Country') })
          .children(
            countries.map(item =>
              h.button
                .key(item.iso)
                .class(
                  'mx-[0.3rem] flex w-[calc(100%-0.6rem)] items-center gap-[1.1rem] rounded-tg-item px-3 py-[0.45rem] text-left text-[14px] font-medium [&:hover]:bg-tg-hover disabled:opacity-50',
                )
                .attrs({ type: 'button', 'aria-label': countryName(item) })
                .on('click', Message.SelectedCountry({ iso: item.iso }))
                .children(
                  countryFlag(h, item),
                  h.span
                    .class('min-w-0 flex-1 truncate')
                    .children(countryName(item)),
                  h.span.class('text-tg-muted').children(item.dial),
                ),
            ),
          )
      : null,
  )
}

/** The phone number, after its country's code; `onEnter` is the form's button. */
export const phoneRow = (model: Model, onEnter: Message, h: Html.H<Message>) =>
  h.div
    .class(
      'flex w-full items-center gap-2 rounded-tg-field-lg border border-tg-primary px-3 py-0',
    )
    .children(
      h.span
        .class('shrink-0 text-[16px] text-tg-primary')
        .attr('aria-hidden', 'true')
        .children(dialFor(model.countryIso)),
      textField(model, h, {
        id: 'telegram-phone',
        label: t('Phone number'),
        value: Redacted.value(model.phone),
        placeholder: t('Phone number'),
        type: 'tel',
        className: inlineFieldClass,
        onInput: value => Message.UpdatedPhone({ value: Redacted.make(value) }),
        onEnter,
      }),
    )
