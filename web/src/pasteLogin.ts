// "Paste a session" (networkLogin.ts): the second way in where a network
// logs in on its own page. The person copies a login they made in their own
// browser: Discord's token, or another network's cookies. The shell takes
// what the network needs and asks the network before it keeps the account
// (crates/network/src/paste.rs).
//
// The text acts as the person: it is redacted in the Model, and leaves it
// with the submit, whatever the network answers (main.ts).

import * as Redacted from 'effect/Redacted'
import type { View } from 'effect/ui'
import type { Html } from 'effect/ui/html'

import type { Login } from './login'
import type { Model } from './main'
import { Message } from './message'
import type { Network } from './networks'
import { english, t } from './words'

type NetworkLogin = Login & { readonly _tag: 'Network' }

type Source = {
  /** The site as the person knows it. */
  readonly site: string
  /** Whose requests carry the session. */
  readonly host: string
  /** What a pasted session lacks. */
  readonly note?: string
}

/** The networks whose cookies are the session. */
const COOKIES: { readonly [N in Network]?: Source } = {
  instagram: { site: 'Instagram', host: 'www.instagram.com' },
  messenger: { site: 'Facebook', host: 'www.facebook.com' },
  tiktok: {
    site: 'TikTok',
    host: 'www.tiktok.com',
    note: english(
      'TikTok’s key for sending is not in the cookies: it may refuse messages you send from here.',
    ),
  },
  googlechat: { site: 'Google Chat', host: 'chat.google.com' },
  linkedin: { site: 'LinkedIn', host: 'www.linkedin.com' },
  x: { site: 'X', host: 'x.com' },
}

/** Whether a network takes a pasted session. */
export const canPaste = (network: Network): boolean =>
  network === 'discord' || COOKIES[network] !== undefined

/** Whether the login view asks for a pasted session. */
export const isPasting = (login: NetworkLogin): boolean =>
  login.method === 'Keys' && canPaste(login.network)

/** Whether something is pasted. */
export const hasPaste = (login: NetworkLogin): boolean =>
  isPasting(login) &&
  login.keys?.[0] !== undefined &&
  Redacted.value(login.keys[0]).trim() !== ''

const noteClass = 'text-tg-muted text-center text-[15px] leading-6'

const linkClass =
  'bg-transparent px-2 py-[0.35rem] text-[15px] font-medium case-tg-action tracking-tg-action text-tg-primary disabled:opacity-50'

const headingClass = 'text-[15px] font-semibold text-tg-text'

/** Where to find it, on a computer and on a phone. */
const steps = (
  network: Network,
): { readonly computer: ReadonlyArray<string>; readonly phone: string } => {
  const source = COOKIES[network]
  return source === undefined
    ? {
        computer: [
          t('Open discord.com in your browser, logged in'),
          t('Press F12, choose Network, then open any chat in Discord'),
          t(
            'Click the request called messages. Under Request Headers, copy the value of authorization',
          ),
        ],
        phone: t(
          'Discord’s phone app does not show its token: copy it on a computer.',
        ),
      }
    : {
        computer: [
          t('Open {host} in your browser, logged in', { host: source.host }),
          t('Press F12, choose Network, then reload the page'),
          t(
            'Right-click the first request to {host} and choose Copy → Copy as cURL',
            { host: source.host },
          ),
        ],
        phone: t(
          'Phone browsers do not show this. Copy it on a computer, or use Firefox with a cookie extension you trust and export the site’s cookies as JSON.',
        ),
      }
}

/** The way to the paste, under a network's own login. */
export const pasteLink = (
  model: Model,
  network: Network,
  h: Html.H<Message>,
) =>
  canPaste(network)
    ? h.button
        .class(linkClass)
        .attrs({ type: 'button' })
        .disabled(model.status === 'Busy')
        .on('click', Message.ClickedNetwork({ network, method: 'Keys' }))
        .children(t('Paste a session'))
    : null

export const pasteLogin = (
  model: Model,
  h: Html.H<Message>,
): View.Input<Message> => {
  const { login } = model
  if (login._tag !== 'Network') {
    return null
  }
  const { network } = login
  const busy = model.status === 'Busy'
  const key = login.keys?.[0]
  const label =
    network === 'discord' ? t('Discord token') : t('Cookies or copied request')
  const { computer, phone } = steps(network)
  const note = COOKIES[network]?.note
  return h.div.class('flex w-full flex-col gap-4').children(
    h.p
      .class('text-center text-[15px] font-medium leading-6 text-tg-text')
      .attr('role', 'note')
      .children(
        t('This gives full access to your account. Paste only your own.'),
      ),
    h.form
      .class('flex w-full flex-col gap-3')
      .on('submit', Message.SubmittedLoginKeys(), { preventDefault: true })
      .children(
        h.input
          .class(
            'w-full rounded-tg-field-lg border border-tg-border bg-transparent px-4 py-3 text-[16px] text-tg-text outline-none placeholder:text-tg-muted focus:border-tg-primary',
          )
          .attrs({
            type: 'password',
            autocomplete: 'off',
            autocapitalize: 'off',
            spellcheck: 'false',
            placeholder: label,
            'aria-label': label,
          })
          .disabled(busy)
          .value(key === undefined ? '' : Redacted.value(key))
          .on('input', ({ value }) =>
            Message.UpdatedLoginKey({ place: 0, value: Redacted.make(value) }),
          ),
        h.button
          .class(
            'w-full rounded-tg-button-lg bg-tg-primary px-4 py-[0.8rem] text-[15px] font-semibold case-tg-action tracking-tg-action text-tg-primary-text disabled:opacity-50',
          )
          .attrs({ type: 'submit' })
          .disabled(busy || !hasPaste(login))
          .children(busy ? t('Checking…') : t('Log in')),
      ),
    h.h2.class(headingClass).children(t('On a computer')),
    h.ol
      .class(
        'm-0 flex w-full list-decimal flex-col gap-[0.55rem] pl-5 text-[15px] leading-[1.35] text-tg-text',
      )
      .children(computer.map(step => h.li.children(step))),
    network === 'discord'
      ? null
      : h.p
          .class('text-[15px] leading-[1.35] text-tg-muted')
          .children(
            t(
              'The site’s cookies as JSON or a Cookie header work too. Only what this app needs is kept.',
            ),
          ),
    h.h2.class(headingClass).children(t('On a phone')),
    h.p.class('text-[15px] leading-[1.35] text-tg-text').children(phone),
    h.p
      .class(noteClass)
      .children(
        t(
          'That browser and this app then share one session. Do not log out there: it ends here too.',
        ),
      ),
    note === undefined ? null : h.p.class(noteClass).children(t(note)),
    h.button
      .class(`${linkClass} self-center`)
      .attrs({ type: 'button' })
      .disabled(busy)
      .on(
        'click',
        Message.ClickedNetwork({
          network,
          method: network === 'discord' ? 'Qr' : 'Window',
        }),
      )
      .children(
        network === 'discord'
          ? t('Use a QR code instead')
          : t('Log in on {site}’s page instead', {
              site: COOKIES[network]?.site ?? '',
            }),
      ),
  )
}
