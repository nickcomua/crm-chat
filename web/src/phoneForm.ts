/**
 * The phone number of a login, for every network that asks for one: the
 * country, its code, the number, and the whole of it as it will be sent.
 * What is typed is read by phone.ts; the countries are countries.ts'.
 */
import * as Array from 'effect/Array'
import * as Effect from 'effect/Effect'
import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import * as Schema from 'effect/Schema'
import { Command, type Component } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import {
  type Country,
  countries,
  countryName,
  flagEmoji,
  guessCountry,
  searchCountries,
} from './countries'
import { DIALOG, closeButton } from './dialogParts'
import { emojiImage } from './emoji'
import { searchIcon } from './icons'
import { textField } from './loginFields'
import type { Model } from './main'
import { Message } from './message'
import {
  type PhoneEntry,
  chooseCountry,
  lengthNote,
  planOf,
  spelledNumber,
  typeCode,
  typeNumber,
  wholeNumber,
} from './phone'
import { TYPE, searchField } from './settingsParts'
import { PRESS_WHOLE } from './whoButton'
import { t } from './words'

type H = Html.H<Message>
type Step = Component.Step<Model, Message, never>
type Of<T extends Message['_tag']> = Extract<Message, { readonly _tag: T }>

const NUMBER_FIELD = 'telegram-phone'

/** Where this device keeps the countries whose numbers were used last. */
const RECENT_KEY = 'crm-chat.recent-countries'
const RECENT_MOST = 4

/** The number as the form has it. */
const entryOf = ({ countryIso, countryDial, phone }: Model): PhoneEntry => ({
  iso: countryIso,
  dial: countryDial,
  typed: Redacted.value(phone),
})

const enter = ($: Step, { iso, dial, typed }: PhoneEntry): Step =>
  $.evolve({
    countryIso: iso,
    countryDial: dial,
    phone: Redacted.make(typed),
  })

/** "+84912345678", as it goes to the network; '' where it is not whole. */
export const phoneToSend = (model: Model): string => wholeNumber(entryOf(model))

/** "+84 912 345 678". */
export const phoneToRead = (model: Model): string =>
  spelledNumber(entryOf(model))

/** What is missing before a login can begin with the number, or ''. */
export const phoneMissing = (model: Model): string =>
  phoneToSend(model) !== ''
    ? ''
    : model.countryDial === '' && /\d/.test(Redacted.value(model.phone))
      ? t('Choose the country of the number')
      : t('Enter your phone number')

/** The device's country by its SIM, which only the Android app is told. */
const simCountry = (): string => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  if (typeof bridge !== 'object' || bridge === null) {
    return ''
  }
  const ask: unknown = Reflect.get(bridge, 'simCountry')
  const answer: unknown =
    typeof ask === 'function' ? Reflect.apply(ask, bridge, []) : ''
  return typeof answer === 'string' ? answer : ''
}

const decodeRecent = Schema.decodeUnknownOption(
  Schema.fromJsonString(Schema.Array(Schema.String)),
)

const recentHere = (): ReadonlyArray<string> => {
  try {
    return Option.getOrElse(
      decodeRecent(localStorage.getItem(RECENT_KEY) ?? ''),
      () => [],
    ).filter(iso => planOf(iso) !== undefined)
  } catch {
    return []
  }
}

/** The countries the form begins with: the one used last, else a guess. */
export const startCountries = () => {
  const recentCountries = recentHere()
  const guessedCountry = guessCountry({
    sim: simCountry(),
    zone: new Intl.DateTimeFormat().resolvedOptions().timeZone,
    languages: navigator.languages,
  })
  const countryIso = recentCountries[0] ?? guessedCountry
  return {
    recentCountries,
    guessedCountry,
    countryIso,
    countryDial: planOf(countryIso)?.dial ?? '',
  }
}

/** Keeps the countries used last in localStorage. */
export const StoreRecentCountries = Command.make(
  'StoreRecentCountries',
  { args: { json: Schema.String } },
  ({ json }) =>
    Effect.sync(() => {
      try {
        localStorage.setItem(RECENT_KEY, json)
      } catch {
        // Still first in this tab when storage is blocked.
      }
      return Message.CompletedQuietly()
    }),
)

/**
 * The number's field takes the focus, its end: after the country was chosen
 * or its code was typed. Later than the closed list gives its own back.
 */
export const FocusNumber = Command.make('FocusNumber', {}, () =>
  Effect.sleep('50 millis').pipe(
    Effect.andThen(
      Effect.sync(() => {
        const field = document.getElementById(NUMBER_FIELD)
        if (field instanceof HTMLInputElement) {
          field.focus()
          field.setSelectionRange(field.value.length, field.value.length)
        }
        return Message.CompletedQuietly()
      }),
    ),
  ),
)

/** The country of the number a login begins with is the first next time. */
export const usedCountry = ($: Step): Step => {
  const { countryIso, recentCountries } = $.model
  if (countryIso === '' || recentCountries[0] === countryIso) {
    return $
  }
  const recent = [
    countryIso,
    ...recentCountries.filter(iso => iso !== countryIso),
  ].slice(0, RECENT_MOST)
  return $.evolve({ recentCountries: recent }).run(
    StoreRecentCountries.make({ json: JSON.stringify(recent) }),
  )
}

export const phoneUpdates = {
  UpdatedPhone: ($: Step, { value }: Of<'UpdatedPhone'>): Step =>
    enter($, typeNumber(entryOf($.model), Redacted.value(value))),
  UpdatedPhoneCode: ($: Step, { value }: Of<'UpdatedPhoneCode'>): Step => {
    const before = entryOf($.model)
    const after = typeCode(before, Redacted.value(value))
    const next = enter($, after)
    return after.typed === before.typed ? next : next.run(FocusNumber.make())
  },
  ClickedCountry: ($: Step): Step =>
    $.evolve({ countryOpen: open => !open, countryQuery: '' }),
  UpdatedCountryQuery: ($: Step, { value }: Of<'UpdatedCountryQuery'>): Step =>
    $.evolve({ countryQuery: value }),
  SelectedCountry: ($: Step, { iso }: Of<'SelectedCountry'>): Step =>
    planOf(iso) === undefined
      ? $
      : enter($, chooseCountry(entryOf($.model), iso))
          .evolve({ countryOpen: false, countryQuery: '' })
          .run(FocusNumber.make()),
}

/** Apple's drawing, as of every emoji here, so it looks the same anywhere. */
const flag = (iso: string, h: H) => {
  const image = emojiImage(flagEmoji(iso))
  return image === undefined
    ? h.span
        .class(
          'inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-tg-badge bg-tg-hover text-[12px] font-semibold text-tg-muted',
        )
        .attr('aria-hidden', 'true')
        .children(iso === '' ? '?' : iso)
    : h.img
        .class('h-6 w-6 shrink-0')
        .attrs({ src: image, alt: '', loading: 'lazy', decoding: 'async' })
}

const box =
  'w-full rounded-tg-field-lg border border-tg-border text-[16px] text-tg-text'

const countryButton = (model: Model, h: H) => {
  const { countryIso: iso } = model
  const name =
    iso === ''
      ? model.countryDial.length === 3
        ? t('Unknown code')
        : t('Choose the country')
      : countryName(iso)
  return h.button
    .class(
      `${box} flex min-h-12 cursor-pointer items-center gap-3 bg-transparent px-4 py-2 text-left hover:bg-tg-hover focus-visible:outline-2 focus-visible:outline-tg-primary disabled:cursor-default`,
    )
    .attrs({
      type: 'button',
      'aria-label': t('Country'),
      'aria-description': name,
      'aria-haspopup': 'dialog',
      'aria-expanded': `${model.countryOpen}`,
    })
    .disabled(model.status === 'Busy')
    .on('click', Message.ClickedCountry())
    .children(
      flag(iso, h),
      h.span.class('min-w-0 flex-1 break-words').children(name),
      h.span.class('text-tg-muted').attr('aria-hidden', 'true').children('▾'),
    )
}

const partClass =
  'min-w-0 border-0 bg-transparent py-3 text-[16px] text-tg-text outline-none placeholder:text-tg-muted'

/** What is under the fields: the number as it will be sent, and a hint. */
const readOver = (model: Model, h: H) => {
  const whole = phoneToRead(model)
  const note = lengthNote(entryOf(model))
  // Two lines are kept for it, so the button does not move while typing.
  return h.div
    .class('flex min-h-11 flex-col px-1 text-[14px] leading-[1.375rem]')
    .attr('id', 'phone-read-over')
    .children(
      whole === ''
        ? h.span
            .class('text-tg-muted')
            .children(t('You can paste the whole number here too.'))
        : h.span
            .class('break-words text-tg-muted')
            .children(
              t('Will be sent as'),
              ' ',
              h.span
                .class('font-semibold whitespace-nowrap text-tg-text')
                .children(whole),
            ),
      note === undefined || whole === ''
        ? null
        : h.span
            .class('text-tg-muted')
            .children(
              t('Digits after the code: {count}, usually {usual}.', note),
            ),
    )
}

/** The whole form but its button, which `onEnter` is. */
export const phoneFields = (model: Model, onEnter: Message, h: H) =>
  h.div.class('flex w-full flex-col gap-3').children(
    countryButton(model, h),
    h.div
      .class(`${box} flex items-center focus-within:border-tg-primary`)
      .children(
        h.input
          .class(`${partClass} shrink-0 pl-4`)
          .attrs({
            id: 'phone-code',
            type: 'tel',
            autocomplete: 'tel-country-code',
            // As wide as "+380" is, in the largest letters too.
            size: '5',
            placeholder: '+',
            'aria-label': t('Country code'),
          })
          .disabled(model.status === 'Busy')
          .value(model.countryDial === '' ? '' : `+${model.countryDial}`)
          .on('input', ({ value }) =>
            Message.UpdatedPhoneCode({ value: Redacted.make(value) }),
          )
          .on('keydown', ({ key }) => (key === 'Enter' ? onEnter : undefined)),
        h.span
          .class('h-6 w-px shrink-0 bg-tg-border')
          .attr('aria-hidden', 'true'),
        textField(model, h, {
          id: NUMBER_FIELD,
          label: t('Phone number'),
          value: Redacted.value(model.phone),
          placeholder: t('Phone number'),
          type: 'tel',
          className: `${partClass} w-full flex-1 px-3`,
          describedBy: 'phone-read-over',
          onInput: value =>
            Message.UpdatedPhone({ value: Redacted.make(value) }),
          onEnter,
        }),
      ),
    readOver(model, h),
  )

const countryRow = (country: Country, chosen: boolean, h: H) => {
  const name = countryName(country.iso)
  return h.li.key(country.iso).children(
    h.button
      .class(
        `tg-country-row flex min-h-11 w-full cursor-pointer items-center gap-3 rounded-tg-row border-0 px-3 py-1.5 text-left text-[16px] focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-tg-primary ${PRESS_WHOLE} ${
          chosen
            ? 'bg-tg-selected text-tg-selected-text'
            : 'bg-transparent text-tg-text hover:bg-tg-hover'
        }`,
      )
      .attrs({
        type: 'button',
        'aria-label': `${name}, ${country.dial}`,
        ...(chosen ? { 'aria-current': 'true' } : {}),
      })
      .on('click', Message.SelectedCountry({ iso: country.iso }))
      .children(
        flag(country.iso, h),
        h.span.class('min-w-0 flex-1 break-words').children(name),
        h.span
          .class(chosen ? 'shrink-0' : 'shrink-0 text-tg-muted')
          .children(country.dial),
      ),
  )
}

const countryGroup = (
  title: string,
  rows: ReadonlyArray<Country>,
  model: Model,
  h: H,
) =>
  rows.length === 0
    ? null
    : h.div.key(title).children(
        h.h3
          .class(`m-0 px-3 pt-3 pb-1 ${TYPE.heading} ${TYPE.accent}`)
          .children(title),
        h.ul
          .class('m-0 list-none p-0')
          .attr('aria-label', title)
          .children(
            ...rows.map(row =>
              countryRow(row, row.iso === model.countryIso, h),
            ),
          ),
      )

/**
 * The list of countries, over the login: from the top and as high as the
 * screen is on a phone, so its search is never under the keyboard.
 */
export const countryDialog = (model: Model, h: H) => {
  if (!model.countryOpen) {
    return null
  }
  const query = model.countryQuery.trim()
  const found = searchCountries(query)
  const first = Array.dedupe([
    ...model.recentCountries,
    ...(model.guessedCountry === '' ? [] : [model.guessedCountry]),
  ])
  const [best] = found
  return h.div
    .key('countries')
    .class(
      'fixed inset-0 z-100 flex items-start justify-center bg-black/45 md:items-center md:p-4',
    )
    .children(
      h.div
        .class(
          'animate-menu-in flex h-dvh w-full flex-col bg-tg-panel text-tg-text md:h-[min(40rem,calc(100dvh-2rem))] md:max-w-[26rem] md:rounded-tg-panel md:shadow-tg-panel',
        )
        .attrs({
          role: 'dialog',
          'aria-modal': 'true',
          'aria-label': t('Country'),
        })
        .children(
          h.div
            .class(DIALOG.listHead)
            .children(
              h.h2.class(DIALOG.title).children(t('Country')),
              closeButton(t('Close'), Message.ClickedCountry(), h),
            ),
          h.div
            .class('shrink-0 px-3 pb-2')
            .on('keydown', ({ key }) =>
              key === 'Enter' && query !== '' && best !== undefined
                ? Message.SelectedCountry({ iso: best.iso })
                : undefined,
            )
            .children(
              searchField(
                {
                  label: t('Search by name or code'),
                  value: model.countryQuery,
                },
                value => Message.UpdatedCountryQuery({ value }),
                searchIcon(h),
                h,
              ),
              h.p
                .class('sr-only')
                .attr('role', 'status')
                .children(
                  query === ''
                    ? ''
                    : t('Countries found: {count}', { count: found.length }),
                ),
            ),
          h.div
            .class(
              'min-h-0 flex-1 overflow-y-auto overscroll-contain px-2 pb-3',
            )
            .children(
              ...(query === ''
                ? [
                    countryGroup(
                      t('Suggested'),
                      first.flatMap(iso =>
                        countries.filter(country => country.iso === iso),
                      ),
                      model,
                      h,
                    ),
                    countryGroup(t('All countries'), found, model, h),
                  ]
                : found.length === 0
                  ? [
                      h.p
                        .key('none')
                        .class(
                          'm-0 px-4 py-8 text-center text-[15px] text-tg-muted',
                        )
                        .children(t('No country by that name or code')),
                    ]
                  : [countryGroup(t('Found'), found, model, h)]),
            ),
        ),
    )
}
