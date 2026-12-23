import * as Array from 'effect/Array'
import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import type { Html } from 'effect/ui/html'
import { Button, Input } from 'effect/ui/kit'

import {
  countries,
  countryByIso,
  defaultCountryIso,
  dialFor,
} from './countries'
import { countryFlag } from './flag'
import { Login, type LoginAnswer, asksAnswer } from './login'
import type { Model } from './main'
import { Message } from './message'
import {
  choosesNetwork,
  networkChooser,
  networkLogin,
  otherNetworks,
} from './networkLogin'
import { networkName } from './networks'
import { proxyButtons } from './proxy'

const titleClass = 'text-center text-[1.6rem] font-semibold tracking-[-0.02em]'

const fieldClass =
  'w-full rounded-xl border border-tg-border bg-transparent px-4 py-3 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary'

const inlineFieldClass =
  'w-full min-w-0 flex-1 rounded-xl border-0 bg-transparent px-4 py-3 text-[16px] text-tg-text outline-none placeholder:text-tg-muted'

const primaryClass =
  'w-full rounded-xl bg-tg-primary px-4 py-[0.8rem] text-[15px] font-semibold uppercase tracking-[0.04em] text-tg-primary-text disabled:opacity-50'

const linkClass =
  'w-full rounded-xl bg-tg-link-bg px-4 py-3 text-[14px] font-semibold uppercase tracking-[0.04em] text-tg-primary disabled:opacity-50'

const textLinkClass =
  'bg-transparent px-2 py-[0.35rem] text-[15px] font-medium uppercase tracking-[0.04em] text-tg-primary'

const stepClass =
  'flex gap-3 [counter-increment:step] before:flex before:size-[1.4rem] before:shrink-0 before:items-center before:justify-center before:rounded-[999px] before:bg-[color-mix(in_srgb,var(--tg-primary)_16%,transparent)] before:text-[12px] before:font-semibold before:text-tg-primary before:content-[counter(step)]'

const logo = (h: Html.H<Message>) =>
  h.svg
    .attrs({
      class: 'h-[6.5rem] w-[6.5rem]',
      viewBox: '0 0 64 64',
      'aria-hidden': 'true',
    })
    .children(
      h.circle.attrs({
        class: 'fill-tg-primary',
        cx: '32',
        cy: '32',
        r: '32',
      }),
      h.path.attrs({
        fill: '#FFFFFF',
        d: 'M16.8 32.4 46.2 19.4c1.3-.6 2.6.7 2.1 2.1L41.2 46c-.3 1.3-1.8 1.8-2.8 1l-7.6-4.8-4 3.8c-.5.4-1.2.2-1.3-.4l-.5-6.4 15-13.4-18.6 11.6-6.4-2.2c-1.4-.5-1.4-2.4.2-2.8z',
      }),
    )

const textField = (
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

const action = (
  label: string,
  message: Message,
  disabled: boolean,
  className: string,
  h: Html.H<Message>,
) =>
  Button(h, {
    props: { disabled },
    onPress: message,
  })
    .class(className)
    .children(label)

const selectedCountry = (model: Model) =>
  Option.getOrElse(countryByIso(model.countryIso), () =>
    Option.getOrElse(countryByIso(defaultCountryIso), () => countries[0]!),
  )

const countryPicker = (model: Model, h: Html.H<Message>) => {
  const country = selectedCountry(model)
  return h.div.class('relative w-full').children(
    h.button
      .class(
        'flex w-full items-center gap-3 rounded-xl border border-tg-border p-3 text-left text-[16px]',
      )
      .attrs({
        type: 'button',
        'aria-label': 'Country',
        'aria-expanded': `${model.countryOpen}`,
      })
      .disabled(model.status === 'Busy')
      .on('click', Message.ClickedCountry())
      .children(
        countryFlag(h, country),
        h.span
          .class('min-w-0 flex-1 truncate text-left')
          .children(country.name),
        h.span.class('text-tg-muted').attr('aria-hidden', 'true').children('▾'),
      ),
    model.countryOpen
      ? h.div
          .class(
            'absolute left-0 right-0 top-full z-20 mt-1 max-h-64 overflow-y-auto rounded-xl bg-tg-menu px-0 py-1 text-tg-text shadow-[0_0.25rem_1rem_rgba(0,0,0,0.35)] backdrop-blur-[12px]',
          )
          .attrs({ role: 'listbox', 'aria-label': 'Country' })
          .children(
            countries.map(item =>
              h.button
                .key(item.iso)
                .class(
                  'mx-[0.3rem] flex w-[calc(100%-0.6rem)] items-center gap-[1.1rem] rounded-lg px-3 py-[0.45rem] text-left text-[14px] font-medium [&:hover]:bg-tg-hover disabled:opacity-50',
                )
                .attrs({ type: 'button', 'aria-label': item.name })
                .on('click', Message.SelectedCountry({ iso: item.iso }))
                .children(
                  countryFlag(h, item),
                  h.span.class('min-w-0 flex-1 truncate').children(item.name),
                  h.span.class('text-tg-muted').children(item.dial),
                ),
            ),
          )
      : null,
  )
}

const passkeyNote = (model: Model, h: Html.H<Message>) =>
  model.passkeyNote
    ? h.p
        .attr('role', 'status')
        .class('text-tg-muted text-center text-[14px] leading-5')
        .children(
          'Passkey login is not available in this client. Use the QR code or your phone number.',
        )
    : null

const phoneLink = (disabled: boolean, h: Html.H<Message>) =>
  action(
    'Log in by phone number',
    Message.ClickedPhoneForm(),
    disabled,
    linkClass,
    h,
  )

const qrLink = (disabled: boolean, h: Html.H<Message>) =>
  action('Log in by QR code', Message.ClickedQrLogin(), disabled, linkClass, h)

const passkeyLink = (disabled: boolean, h: Html.H<Message>) =>
  action('Log in by passkey', Message.ClickedPasskey(), disabled, linkClass, h)

const textLink = (
  label: string,
  message: Message,
  disabled: boolean,
  h: Html.H<Message>,
) => action(label, message, disabled, textLinkClass, h)

const qrSteps = (h: Html.H<Message>) =>
  h.ol
    .class(
      'm-0 flex w-full list-none flex-col gap-[0.55rem] p-0 text-[15px] leading-[1.35] text-tg-text [counter-reset:step]',
    )
    .children(
      h.li.class(stepClass).children('Open Telegram on your phone'),
      h.li.class(stepClass).children('Go to Settings → Devices → Add Device'),
      h.li
        .class(stepClass)
        .children('Point your phone at this screen to confirm login'),
    )

// Each step has its key: without it the button just pressed became the next
// step's button in the same place, and kept the focus from its field.
const credentialsView = (model: Model, h: Html.H<Message>) =>
  h.div
    .key('phone')
    .class('flex w-full flex-col gap-4')
    .children(
      h.p
        .class('text-tg-muted text-center text-[15px] leading-6')
        .children(
          'Please confirm your country code and enter your phone number.',
        ),
      countryPicker(model, h),
      h.div
        .class(
          'flex w-full items-center gap-2 rounded-xl border border-tg-primary px-3 py-0',
        )
        .children(
          h.span
            .class('shrink-0 text-[16px] text-tg-primary')
            .attr('aria-hidden', 'true')
            .children(dialFor(model.countryIso)),
          textField(model, h, {
            id: 'telegram-phone',
            label: 'Phone number',
            value: Redacted.value(model.phone),
            placeholder: 'Phone number',
            type: 'tel',
            className: inlineFieldClass,
            onInput: value =>
              Message.UpdatedPhone({ value: Redacted.make(value) }),
            onEnter: Message.ClickedPhoneLogin(),
          }),
        ),
      action(
        'Next',
        Message.ClickedPhoneLogin(),
        model.status === 'Busy',
        primaryClass,
        h,
      ),
      qrLink(model.status === 'Busy', h),
      passkeyLink(model.status === 'Busy', h),
      passkeyNote(model, h),
    )

const qrEntry = (model: Model, h: Html.H<Message>) =>
  h.div
    .key('qr-entry')
    .class('flex w-full flex-col items-center gap-4')
    .children(
      h.p
        .class('text-tg-muted text-center text-[15px] leading-6')
        .children('Scan with Telegram app on your phone'),
      qrSteps(h),
      action(
        'Log in by QR code',
        Message.ClickedQrLogin(),
        model.status === 'Busy',
        primaryClass,
        h,
      ),
      phoneLink(model.status === 'Busy', h),
      passkeyLink(model.status === 'Busy', h),
      passkeyNote(model, h),
    )

/** The number typed, as it went to Telegram; '' where the login had none. */
const typedNumber = (model: Model): string => {
  const typed = Redacted.value(model.phone).trim()
  return model.authEntry !== 'Phone' || typed === ''
    ? ''
    : typed.startsWith('+')
      ? typed
      : `${dialFor(model.countryIso)} ${typed}`
}

type Asked = Readonly<{
  heading: string
  label: string
  placeholder: string
  type: 'password' | 'email'
}>

const asked: Readonly<Record<LoginAnswer, Asked>> = {
  Code: {
    heading: 'Enter code',
    label: 'Login code',
    placeholder: 'Code',
    type: 'password',
  },
  Email: {
    heading: 'Enter your e-mail',
    label: 'E-mail address',
    placeholder: 'E-mail address',
    type: 'email',
  },
  EmailCode: {
    heading: 'Check your e-mail',
    label: 'E-mail code',
    placeholder: 'Code',
    type: 'password',
  },
  Password: {
    heading: 'Two-step verification',
    label: '2FA password',
    placeholder: 'Password',
    type: 'password',
  },
}

const askedText = Login.matchOrElse(
  {
    Password: () => 'Enter your Telegram two-step verification password.',
    Email: () =>
      'Telegram wants an e-mail address for this account. It sends your login codes there.',
    EmailCode: ({ address }) =>
      address === ''
        ? 'Enter the login code Telegram sent to your e-mail.'
        : `Enter the login code Telegram sent to ${address}.`,
  },
  () => 'Enter the login code Telegram sent to your app or phone.',
)

const answerView = (model: Model, step: LoginAnswer, h: Html.H<Message>) => {
  const number = typedNumber(model)
  return h.div
    .key(step)
    .class('flex w-full flex-col gap-4')
    .children(
      h.p
        .class('text-tg-muted text-center text-[15px] leading-6')
        .children(askedText(model.login)),
      // The number the code went to: a wrong one is seen here, and put right.
      number === ''
        ? null
        : h.p.class('m-0 text-center text-[16px] font-medium').children(number),
      textField(model, h, {
        id: 'telegram-answer',
        label: asked[step].label,
        value: Redacted.value(model.answer),
        placeholder: asked[step].placeholder,
        type: asked[step].type,
        onInput: value =>
          Message.UpdatedAnswer({ value: Redacted.make(value) }),
        onEnter: Message.SubmittedAnswer(),
      }),
      action(
        'Continue',
        Message.SubmittedAnswer(),
        model.status === 'Busy',
        primaryClass,
        h,
      ),
      action(
        number === '' ? 'Log in by phone number' : 'Change number',
        Message.ClickedPhoneForm(),
        model.status === 'Busy',
        linkClass,
        h,
      ),
    )
}

const headingFor = (model: Model): string => {
  if (asksAnswer(model.login)) {
    return asked[model.login._tag].heading
  }
  if (model.login._tag === 'Qr' || model.authEntry === 'Qr') {
    return 'Log in by QR Code'
  }
  return 'Sign in to Telegram'
}

/** What the login card is for: Telegram, Add account's list, or a network. */
const cardLabel = (model: Model): string =>
  model.login._tag === 'Choosing'
    ? 'Add account'
    : model.login._tag === 'Network'
      ? `${networkName[model.login.network]} login`
      : 'Telegram login'

/**
 * Whether the card has Cancel: not where there is nothing to go back to, nor
 * where that is the networks' list, which "Other networks" opens.
 */
export const loginCancels = (model: Model): boolean =>
  Array.isReadonlyArrayNonEmpty(model.accounts) ||
  (model.login._tag !== 'Editing' && !choosesNetwork(model))

export const loginScreen = (model: Model, h: Html.H<Message>) => {
  const disabled = model.status === 'Busy'
  const telegram =
    model.login._tag !== 'Choosing' && model.login._tag !== 'Network'
  const showLogo = telegram && model.login._tag !== 'Qr'
  // On a phone the form fills the screen, as in Telegram's apps, with room
  // above it for the theme button; from `md` up it is a card.
  return h.div
    .class('flex min-h-dvh justify-center md:items-center md:px-6 md:py-10')
    .children(
      h.section
        .class(
          'flex w-full flex-col items-center justify-center gap-5 bg-tg-card px-6 pt-16 pb-8 text-tg-text md:max-w-[392px] md:rounded-[28px] md:py-8 md:shadow-[0_16px_40px_rgba(0,0,0,0.12)]',
        )
        .attr('aria-label', cardLabel(model))
        .children(
          showLogo ? logo(h) : null,
          !telegram || model.login._tag === 'Qr'
            ? null
            : h.h1.class(titleClass).children(headingFor(model)),
          Login.match(model.login, {
            Choosing: () => networkChooser(model, h),
            Network: ({ network }) =>
              network === 'telegram' ? null : networkLogin(model, network, h),
            Closed: () => null,
            Editing: () =>
              model.authEntry === 'Phone'
                ? credentialsView(model, h)
                : qrEntry(model, h),
            Code: () => answerView(model, 'Code', h),
            Email: () => answerView(model, 'Email', h),
            EmailCode: () => answerView(model, 'EmailCode', h),
            Password: () => answerView(model, 'Password', h),
            Qr: ({ image }) =>
              h.div
                .key('qr')
                .class('flex w-full flex-col items-center gap-4')
                .children(
                  h.img
                    .class('w-64 rounded-2xl bg-[#f4f8fb] p-3')
                    .attrs({ src: image, alt: 'Telegram login QR code' }),
                  h.h1.class(titleClass).children('Log in by QR Code'),
                  h.p
                    .class('text-tg-muted text-center text-[15px] leading-6')
                    .children('Scan with Telegram app on your phone'),
                  qrSteps(h),
                  textLink(
                    'Log in by phone number',
                    Message.ClickedPhoneForm(),
                    disabled,
                    h,
                  ),
                  textLink(
                    'Log in by passkey',
                    Message.ClickedPasskey(),
                    disabled,
                    h,
                  ),
                  passkeyNote(model, h),
                ),
          }),
          telegram && choosesNetwork(model) ? otherNetworks(model, h) : null,
          model.login._tag === 'Choosing'
            ? null
            : h.div
                .key('proxies')
                .children(
                  proxyButtons(
                    model,
                    [
                      model.login._tag === 'Network'
                        ? model.login.network
                        : 'telegram',
                    ],
                    h,
                  ),
                ),
          loginCancels(model)
            ? action('Cancel', Message.ClickedCancel(), disabled, linkClass, h)
            : null,
          disabled && telegram
            ? h.p
                .attr('role', 'status')
                .class('text-sm text-tg-muted')
                .children('Connecting to Telegram…')
            : null,
        ),
    )
}
