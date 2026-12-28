import * as Array from 'effect/Array'
import * as Redacted from 'effect/Redacted'
import type { Html } from 'effect/ui/html'
import { Button } from 'effect/ui/kit'

import { dialFor } from './countries'
import { Login, type LoginAnswer, asksAnswer } from './login'
import { countryPicker, phoneRow, textField } from './loginFields'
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
import { english, t } from './words'

const titleClass = 'text-center text-[1.6rem] font-semibold tracking-[-0.02em]'

const primaryClass =
  'w-full rounded-tg-button-lg bg-tg-primary px-4 py-[0.8rem] text-[15px] font-semibold case-tg-action tracking-tg-action text-tg-primary-text disabled:opacity-50'

const linkClass =
  'min-h-11 w-full rounded-tg-button-lg bg-transparent px-4 py-2 text-[15px] font-medium case-tg-action tracking-tg-action text-tg-primary hover:bg-tg-hover disabled:opacity-50'

const textLinkClass =
  'min-h-11 rounded-tg-button-lg bg-transparent px-4 py-1 hover:bg-tg-hover text-[15px] font-medium case-tg-action tracking-tg-action text-tg-primary'

const stepClass =
  'flex gap-3 [counter-increment:step] before:flex before:size-[1.4rem] before:shrink-0 before:items-center before:justify-center before:rounded-tg-badge before:bg-[color-mix(in_srgb,var(--tg-primary)_16%,transparent)] before:text-[12px] before:font-semibold before:text-tg-primary before:content-[counter(step)]'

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

const passkeyNote = (model: Model, h: Html.H<Message>) =>
  model.passkeyNote
    ? h.p
        .attr('role', 'status')
        .class('text-tg-muted text-center text-[14px] leading-5')
        .children(
          t(
            'Passkey login is not available in this client. Use the QR code or your phone number.',
          ),
        )
    : null

const phoneLink = (disabled: boolean, h: Html.H<Message>) =>
  action(
    t('Log in by phone number'),
    Message.ClickedPhoneForm(),
    disabled,
    linkClass,
    h,
  )

const qrLink = (disabled: boolean, h: Html.H<Message>) =>
  action(
    t('Log in by QR code'),
    Message.ClickedQrLogin(),
    disabled,
    linkClass,
    h,
  )

const passkeyLink = (disabled: boolean, h: Html.H<Message>) =>
  action(
    t('Log in by passkey'),
    Message.ClickedPasskey(),
    disabled,
    linkClass,
    h,
  )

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
      h.li.class(stepClass).children(t('Open Telegram on your phone')),
      h.li
        .class(stepClass)
        .children(t('Go to Settings → Devices → Add Device')),
      h.li
        .class(stepClass)
        .children(t('Point your phone at this screen to confirm login')),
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
          t('Please confirm your country code and enter your phone number.'),
        ),
      countryPicker(model, h),
      phoneRow(model, Message.ClickedPhoneLogin(), h),
      action(
        t('Next'),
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
        .children(t('Scan with Telegram app on your phone')),
      qrSteps(h),
      action(
        t('Log in by QR code'),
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
    heading: english('Enter code'),
    label: english('Login code'),
    placeholder: english('Code'),
    type: 'password',
  },
  Email: {
    heading: english('Enter your e-mail'),
    label: english('E-mail address'),
    placeholder: english('E-mail address'),
    type: 'email',
  },
  EmailCode: {
    heading: english('Check your e-mail'),
    label: english('E-mail code'),
    placeholder: english('Code'),
    type: 'password',
  },
  Password: {
    heading: english('Two-step verification'),
    label: english('2FA password'),
    placeholder: english('Password'),
    type: 'password',
  },
}

const askedText = Login.matchOrElse(
  {
    Password: () => t('Enter your Telegram two-step verification password.'),
    Email: () =>
      t(
        'Telegram wants an e-mail address for this account. It sends your login codes there.',
      ),
    EmailCode: ({ address }) =>
      address === ''
        ? t('Enter the login code Telegram sent to your e-mail.')
        : t('Enter the login code Telegram sent to {address}.', { address }),
  },
  () => t('Enter the login code Telegram sent to your app or phone.'),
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
        label: t(asked[step].label),
        value: Redacted.value(model.answer),
        placeholder: t(asked[step].placeholder),
        type: asked[step].type,
        onInput: value =>
          Message.UpdatedAnswer({ value: Redacted.make(value) }),
        onEnter: Message.SubmittedAnswer(),
      }),
      action(
        t('Continue'),
        Message.SubmittedAnswer(),
        model.status === 'Busy',
        primaryClass,
        h,
      ),
      action(
        number === '' ? t('Log in by phone number') : t('Change number'),
        Message.ClickedPhoneForm(),
        model.status === 'Busy',
        linkClass,
        h,
      ),
    )
}

const headingFor = (model: Model): string => {
  if (asksAnswer(model.login)) {
    return t(asked[model.login._tag].heading)
  }
  if (model.login._tag === 'Qr' || model.authEntry === 'Qr') {
    return t('Log in by QR Code')
  }
  return t('Sign in to Telegram')
}

/** What the login card is for: Telegram, Add account's list, or a network. */
const cardLabel = (model: Model): string =>
  model.login._tag === 'Choosing'
    ? t('Add account')
    : model.login._tag === 'Network'
      ? `${networkName[model.login.network]} login`
      : t('Telegram login')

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
          'tg-login-card flex w-full flex-col items-center justify-center gap-5 bg-tg-card px-6 pt-16 pb-8 text-tg-text md:max-w-[392px] md:rounded-tg-login md:py-8 md:shadow-tg-login',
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
                .class('flex w-full flex-col items-center gap-3')
                .children(
                  h.img
                    .class(
                      'w-64 rounded-tg-panel bg-[#f4f8fb] p-3 [@media(max-height:820px)]:w-48',
                    )
                    .attrs({ src: image, alt: t('Telegram login QR code') }),
                  h.h1.class(titleClass).children(t('Log in by QR Code')),
                  h.p
                    .class('text-tg-muted text-center text-[15px] leading-6')
                    .children(t('Scan with Telegram app on your phone')),
                  qrSteps(h),
                  textLink(
                    t('Log in by phone number'),
                    Message.ClickedPhoneForm(),
                    disabled,
                    h,
                  ),
                  textLink(
                    t('Log in by passkey'),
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
            ? action(
                t('Cancel'),
                Message.ClickedCancel(),
                disabled,
                linkClass,
                h,
              )
            : null,
          disabled && telegram
            ? h.p
                .attr('role', 'status')
                .class('text-sm text-tg-muted')
                .children(t('Connecting to Telegram…'))
            : null,
        ),
    )
}
