import * as Array from 'effect/Array'
import * as Option from 'effect/Option'
import * as Redacted from 'effect/Redacted'
import type { Html } from 'effect/ui/html'
import { Button, Input } from 'effect/ui/kit'

import { countries, countryByIso, defaultCountryIso, dialFor } from './countries'
import { countryFlag } from './flag'
import { Login } from './login'
import type { Model } from './main'
import { Message } from './message'

const fieldClass = 'tg-input'

const primaryClass = 'tg-primary'

const linkClass = 'tg-link'

const logo = (h: Html.H<Message>) =>
  h.svg
    .class('tg-logo')
    .attrs({ viewBox: '0 0 64 64', 'aria-hidden': 'true' })
    .children(
      h.circle.class('tg-logo-badge').attrs({ cx: '32', cy: '32', r: '32' }),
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
    readonly type?: 'password' | 'tel'
    readonly className?: string
    readonly onInput: (value: string) => Message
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
      ...(field.type === undefined ? {} : { type: field.type }),
    })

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
  return h.div
    .class('relative w-full')
    .children(
      h.button
        .class('tg-country')
        .attrs({
          type: 'button',
          'aria-label': 'Country',
          'aria-expanded': `${model.countryOpen}`,
        })
        .disabled(model.status === 'Busy')
        .on('click', Message.ClickedCountry())
        .children(
          countryFlag(h, country),
          h.span.class('min-w-0 flex-1 truncate text-left').children(country.name),
          h.span.class('tg-muted').attr('aria-hidden', 'true').children('▾'),
        ),
      model.countryOpen
        ? h.div
            .class('tg-menu tg-country-menu')
            .attrs({ role: 'listbox', 'aria-label': 'Country' })
            .children(
              countries.map(item =>
                h.button
                  .key(item.iso)
                  .class('tg-menu-item')
                  .attrs({ type: 'button', 'aria-label': item.name })
                  .on('click', Message.SelectedCountry({ iso: item.iso }))
                  .children(
                    countryFlag(h, item),
                    h.span.class('min-w-0 flex-1 truncate').children(item.name),
                    h.span.class('tg-muted').children(item.dial),
                  ),
              ),
            )
        : null,
    )
}

const manualApplicationFields = (model: Model, h: Html.H<Message>) =>
  model.appCredentials === 'Manual'
    ? h.div
        .class('flex w-full flex-col gap-3')
        .children(
          h.p
            .class('tg-muted text-center text-[14px] leading-5')
            .children(
              'Use your application credentials from my.telegram.org. A signed-in account stays in this browser.',
            ),
          textField(model, h, {
            id: 'telegram-api-id',
            label: 'API ID',
            value: model.apiId,
            placeholder: 'API ID',
            onInput: value => Message.UpdatedApiId({ value }),
          }),
          textField(model, h, {
            id: 'telegram-api-hash',
            label: 'API hash',
            value: Redacted.value(model.apiHash),
            placeholder: 'API hash',
            type: 'password',
            onInput: value =>
              Message.UpdatedApiHash({ value: Redacted.make(value) }),
          }),
        )
    : null

const passkeyNote = (model: Model, h: Html.H<Message>) =>
  model.passkeyNote
    ? h.p
        .attr('role', 'status')
        .class('tg-muted text-center text-[14px] leading-5')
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
) => action(label, message, disabled, 'tg-text-link', h)

const qrSteps = (h: Html.H<Message>) =>
  h.ol
    .class('tg-steps')
    .children(
      h.li.children('Open Telegram on your phone'),
      h.li.children('Go to Settings → Devices → Add Device'),
      h.li.children('Point your phone at this screen to confirm login'),
    )

const credentialsView = (model: Model, h: Html.H<Message>) =>
  h.div
    .class('flex w-full flex-col gap-4')
    .children(
      h.p
        .class('tg-muted text-center text-[15px] leading-6')
        .children('Please confirm your country code and enter your phone number.'),
      manualApplicationFields(model, h),
      countryPicker(model, h),
      h.div
        .class('tg-phone')
        .children(
          h.span
            .class('tg-dial')
            .attr('aria-hidden', 'true')
            .children(dialFor(model.countryIso)),
          textField(model, h, {
            id: 'telegram-phone',
            label: 'Phone number',
            value: Redacted.value(model.phone),
            placeholder: 'Phone number',
            type: 'tel',
            className: 'tg-input tg-input-inline',
            onInput: value =>
              Message.UpdatedPhone({ value: Redacted.make(value) }),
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
    .class('flex w-full flex-col items-center gap-4')
    .children(
      h.p
        .class('tg-muted text-center text-[15px] leading-6')
        .children('Scan with Telegram app on your phone'),
      qrSteps(h),
      manualApplicationFields(model, h),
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

const answerView = (model: Model, password: boolean, h: Html.H<Message>) =>
  h.div
    .class('flex w-full flex-col gap-4')
    .children(
      h.p
        .class('tg-muted text-center text-[15px] leading-6')
        .children(
          password
            ? 'Enter your Telegram two-step verification password.'
            : 'Enter the login code Telegram sent to your app or phone.',
        ),
      textField(model, h, {
        id: 'telegram-answer',
        label: password ? '2FA password' : 'Login code',
        value: Redacted.value(model.answer),
        placeholder: password ? 'Password' : 'Code',
        type: 'password',
        onInput: value =>
          Message.UpdatedAnswer({ value: Redacted.make(value) }),
      }),
      action(
        'Continue',
        Message.SubmittedAnswer(),
        model.status === 'Busy',
        primaryClass,
        h,
      ),
    )

const headingFor = (model: Model): string => {
  if (model.login._tag === 'Code') {
    return 'Enter code'
  }
  if (model.login._tag === 'Password') {
    return 'Two-step verification'
  }
  if (model.login._tag === 'Qr' || model.authEntry === 'Qr') {
    return 'Log in by QR Code'
  }
  return 'Sign in to Telegram'
}

export const loginScreen = (model: Model, h: Html.H<Message>) => {
  const disabled = model.status === 'Busy'
  const showLogo = model.login._tag !== 'Qr'
  return h.div
    .class('flex min-h-screen items-center justify-center px-6 py-10')
    .children(
      h.section
        .class('login-card')
        .attr('aria-label', 'Telegram login')
        .children(
          showLogo ? logo(h) : null,
          model.login._tag === 'Qr'
            ? null
            : h.h1.class('tg-login-title').children(headingFor(model)),
          Login.match(model.login, {
            Closed: () => null,
            Editing: () =>
              model.authEntry === 'Phone'
                ? credentialsView(model, h)
                : qrEntry(model, h),
            Code: () => answerView(model, false, h),
            Password: () => answerView(model, true, h),
            Qr: ({ image }) =>
              h.div
                .class('flex w-full flex-col items-center gap-4')
                .children(
                  h.img
                    .class('tg-qr')
                    .attrs({ src: image, alt: 'Telegram login QR code' }),
                  h.h1.class('tg-login-title').children('Log in by QR Code'),
                  h.p
                    .class('tg-muted text-center text-[15px] leading-6')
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
          model.login._tag !== 'Editing' ||
          Array.isReadonlyArrayNonEmpty(model.accounts)
            ? action('Cancel', Message.ClickedCancel(), disabled, linkClass, h)
            : null,
          disabled
            ? h.p
                .attr('role', 'status')
                .class('tg-muted text-sm')
                .children('Connecting to Telegram…')
            : null,
        ),
    )
}
